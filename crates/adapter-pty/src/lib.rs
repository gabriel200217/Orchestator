//! Adaptador PTY basado en portable-pty (ConPTY en Windows).
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use orchestator_core::ports::{CommandSpec, OutputSink, PtyHandle, PtySize, PtySpawner};
use orchestator_core::{CoreError, CoreResult};
use portable_pty::{
    ChildKiller, CommandBuilder, MasterPty, PtySize as NativeSize, native_pty_system,
};

#[cfg(windows)]
pub mod job;

const DSR: &[u8] = b"\x1b[6n";
const DSR_REPLY: &[u8] = b"\x1b[1;1R";

pub struct PortablePtySpawner;

struct PortablePtyHandle {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// Agrupa el proceso y sus descendientes (p. ej. claude → node) para matarlos juntos.
    #[cfg(windows)]
    job: Option<job::Job>,
}

fn term_err(e: impl std::fmt::Display) -> CoreError {
    CoreError::Terminal(e.to_string())
}

fn native(size: PtySize) -> NativeSize {
    NativeSize {
        rows: size.rows,
        cols: size.cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl PtySpawner for PortablePtySpawner {
    fn spawn(
        &self,
        spec: &CommandSpec,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Box<dyn PtyHandle>> {
        let pair = native_pty_system()
            .openpty(native(size))
            .map_err(term_err)?;

        let mut cmd = CommandBuilder::new(&spec.program);
        cmd.args(&spec.args);
        cmd.cwd(&spec.cwd);
        for (key, value) in &spec.env {
            cmd.env(key, value);
        }

        let mut child = pair.slave.spawn_command(cmd).map_err(term_err)?;
        #[cfg(windows)]
        let job = match (job::Job::new(), child.process_id()) {
            (Ok(job), Some(pid)) => match job.assign_pid(pid) {
                Ok(()) => Some(job),
                Err(e) => {
                    eprintln!("pty: no se pudo asignar el proceso al Job: {e}");
                    None
                }
            },
            (Err(e), _) => {
                eprintln!("pty: no se pudo crear el Job: {e}");
                None
            }
            (Ok(_), None) => None,
        };
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(term_err)?;
        let writer = Arc::new(Mutex::new(pair.master.take_writer().map_err(term_err)?));
        let reader_writer = writer.clone();
        let killer = child.clone_killer();

        let out_sink = sink.clone();
        std::thread::Builder::new()
            .name("pty-reader".into())
            .spawn(move || {
                let mut buf = [0u8; 8192];
                // ConPTY emite una consulta DSR (ESC[6n) al arrancar y bloquea al hijo
                // hasta recibir respuesta. Se contesta una vez aquí y se filtra de la salida.
                let mut pending_dsr = cfg!(windows);
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let data = &buf[..n];
                            if pending_dsr
                                && let Some(pos) = data.windows(DSR.len()).position(|w| w == DSR)
                            {
                                pending_dsr = false;
                                if let Ok(mut w) = reader_writer.lock() {
                                    let _ = w.write_all(DSR_REPLY).and_then(|()| w.flush());
                                }
                                if pos > 0 {
                                    out_sink.on_output(&data[..pos]);
                                }
                                if pos + DSR.len() < n {
                                    out_sink.on_output(&data[pos + DSR.len()..]);
                                }
                                continue;
                            }
                            out_sink.on_output(data);
                        }
                    }
                }
            })
            .map_err(term_err)?;

        std::thread::Builder::new()
            .name("pty-waiter".into())
            .spawn(move || {
                let code = child.wait().ok().map(|s| s.exit_code() as i32);
                sink.on_exit(code);
            })
            .map_err(term_err)?;

        Ok(Box::new(PortablePtyHandle {
            master: Mutex::new(pair.master),
            writer,
            killer: Mutex::new(killer),
            #[cfg(windows)]
            job,
        }))
    }
}

impl PtyHandle for PortablePtyHandle {
    fn write(&self, data: &[u8]) -> CoreResult<()> {
        let mut writer = self.writer.lock().unwrap();
        writer.write_all(data).map_err(term_err)?;
        writer.flush().map_err(term_err)
    }

    fn resize(&self, size: PtySize) -> CoreResult<()> {
        self.master
            .lock()
            .unwrap()
            .resize(native(size))
            .map_err(term_err)
    }

    fn kill(&self) -> CoreResult<()> {
        #[cfg(windows)]
        if let Some(job) = &self.job {
            let _ = job.terminate();
        }
        let result = self.killer.lock().unwrap().kill();
        // portable-pty 0.9 en Windows invierte el resultado de TerminateProcess:
        // devuelve Err(GetLastError obsoleto) cuando la terminación tiene éxito.
        if cfg!(windows) {
            return Ok(());
        }
        result.map_err(term_err)
    }
}
