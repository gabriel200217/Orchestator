<p align="center">
  <img src="app/app-icon.svg" alt="Icono de Orchestator" width="96" height="96">
</p>

<h1 align="center">Orchestator</h1>

<p align="center">
  App de escritorio para llevar varios proyectos a la vez con agentes de código:<br>
  terminales, tareas, pipeline y métricas en una sola ventana.
</p>

![Dashboard con el tiempo, el costo y el avance de cada proyecto](docs/images/dashboard.png)

<sub>Las capturas muestran la interfaz real con datos de ejemplo.</sub>

## Qué hace

- **Proyectos con uno o varios repos.** Cada sesión se abre en un repo y, si quieres, el agente
  también ve los demás.
- **Terminales integradas.** Abre Claude Code o una shell dentro de la app. Las conversaciones de
  Claude Code se pueden continuar después de cerrarlas.
- **Tareas e hitos.** Estados, dependencias, comentarios, fechas límite y avance por proyecto.
- **Pipeline con roles.** Ocho pasos, de la entrevista inicial a la verificación. Cada uno lanza
  Claude Code con instrucciones propias, que puedes editar por proyecto.
- **Tracker para los agentes.** Un servidor MCP local les permite leer y escribir las tareas y los
  documentos del proyecto.
- **Métricas.** Tiempo activo, tokens, costo estimado, herramientas usadas y actividad de git.

### Tareas

![Tareas de un proyecto agrupadas por hito, con su estado y dependencias](docs/images/tareas.png)

### Pipeline

![Los ocho pasos del pipeline, cada uno con su rol y su estado](docs/images/pipeline.png)

Un paso se desbloquea cuando el anterior está hecho o saltado. Al cerrar la sesión queda "Por
revisar", y eres tú quien lo marca como hecho.

### Terminal

![Sesión de Claude Code a toda la altura, con el consumo de tokens arriba](docs/images/terminal.png)

## Empezar

Orchestator se desarrolla y se prueba en Windows. Necesitas:

- [Rust](https://rustup.rs) 1.85 o posterior
- [Node.js](https://nodejs.org) y [pnpm](https://pnpm.io)
- Los [requisitos de Tauri 2](https://v2.tauri.app/start/prerequisites/) (en Windows, Build Tools de
  C++ y WebView2)
- [Git](https://git-scm.com), para la actividad de los repos
- [Claude Code](https://code.claude.com/docs) en el `PATH`, para abrir agentes y usar el pipeline

```bash
git clone https://github.com/gabriel200217/Orchestator.git
cd Orchestator
pnpm -C app install
pnpm -C app tauri dev
```

Después pulsa **+ Proyecto**, indica la carpeta de un repo y usa **Abrir agente**.

Para generar el instalador:

```bash
pnpm -C app tauri build
```

## Tus datos

Todo se guarda en tu equipo, en `%APPDATA%\dev.orchestator.app`:

| Archivo | Contenido |
| --- | --- |
| `orchestator.db` | Base de datos SQLite con proyectos, tareas, documentos y sesiones |
| `pricing.toml` | Precios para calcular el costo; se crea la primera vez y se puede editar |

Al abrir una versión nueva, la app puede migrar la base de datos, y una versión anterior ya no
podrá abrirla. Haz antes una copia de `orchestator.db`.

El costo es un **equivalente estimado a precio de API**, no lo que pagas por tu suscripción. Los
tokens salen de los transcripts que Claude Code guarda en `~/.claude/projects`. De las llamadas a
herramientas no se guarda el contenido de entrada.

## Herramientas MCP

Claude Code recibe acceso al tracker al abrirse desde Orchestator, con un token distinto por sesión.

| Área | Herramientas |
| --- | --- |
| Contexto | `get_context` |
| Tareas | `list_tasks`, `get_task`, `create_task`, `update_task`, `set_task_status`, `comment_task` |
| Dependencias | `add_dependency`, `remove_dependency` |
| Documentos | `list_docs`, `get_doc`, `create_doc`, `update_doc` |

Un agente no puede marcar una tarea como hecha ni borrar tareas o documentos: deja su trabajo en
revisión y decides tú.

## Arquitectura

El núcleo define el dominio y los puertos (traits). Los adaptadores los implementan, y la app de
Tauri lo une todo.

```mermaid
flowchart LR
  UI["app/src<br>React + xterm.js"] <-->|IPC de Tauri| APP["app/src-tauri<br>composición y comandos"]
  APP --> CORE["crates/core<br>dominio, puertos y servicios"]
  SQL["adapter-sqlite"] --> CORE
  PTY["adapter-pty"] --> CORE
  GIT["adapter-git"] --> CORE
  MCP["adapter-mcp"] --> CORE
  AG["agent-generic<br>agent-claude-code"] --> CORE
```

| Ruta | Responsabilidad |
| --- | --- |
| `crates/core` | Dominio, puertos y servicios, sin IO |
| `crates/adapter-sqlite` | Repositorios y migraciones de SQLite |
| `crates/adapter-pty` | Terminales con `portable-pty` (ConPTY en Windows) |
| `crates/adapter-git` | Commits y cambios, a través de la CLI de git |
| `crates/adapter-mcp` | Servidor MCP local por HTTP |
| `crates/agent-generic` | Agente para cualquier comando del `PATH`; hoy lo usa la shell |
| `crates/agent-claude-code` | Lanzamiento de Claude Code, lectura de transcripts y precios |
| `app/src-tauri` | Raíz de composición y comandos de Tauri |
| `app/src` | Interfaz en React |

### Añadir un agente

1. Crea un crate que implemente `orchestator_core::ports::AgentAdapter`.
2. Si informa de su consumo, devuelve un `TelemetrySource` en `AgentAdapter::telemetry()`.
3. Regístralo en `app/src-tauri/src/state.rs`.

El núcleo no se modifica.

## Desarrollo

```bash
cargo test --workspace                                   # tests de Rust
cargo clippy --workspace --all-targets -- -D warnings    # lint
pnpm -C app test                                         # tests de la interfaz
pnpm -C app build                                        # tipos y build de la interfaz
```

El diseño de cada fase está en [`docs/superpowers`](docs/superpowers), y el estado y las pruebas
pendientes, en [`docs/next-steps.md`](docs/next-steps.md).

## Créditos y licencia

Los roles del pipeline son una adaptación al español de
[mattpocock/skills](https://github.com/mattpocock/skills), con
[licencia MIT](crates/core/roles/LICENSE-mattpocock-skills.md). Orchestator se declara como MIT en
[`Cargo.toml`](Cargo.toml).
