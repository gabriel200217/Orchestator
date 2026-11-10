# Orchestator — Plan 7: Terminales agrupadas por proyecto — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Que cada proyecto muestre solo sus terminales, que el Dashboard no muestre ninguna (sin cortar sesiones), que el sidebar cuente las terminales vivas por proyecto y que archivar avise y cierre las terminales del proyecto.

**Architecture:**
- Un único estado global de pestañas en `App.tsx`, filtrado al pintar. `activeKey` pasa a ser un mapa `projectId → key` (`activeByProject`) y la pestaña activa se deriva con `activeFor`.
- Reglas puras en `app/src/terminals.ts`, con tests en vitest.
- `TerminalTabs` sigue montando **todos** los `TerminalPane` (desmontar uno cierra su sesión) y solo pinta la barra del proyecto seleccionado. En el Dashboard queda montado pero oculto.

**Tech Stack:** React 19 + TypeScript, TanStack Query, xterm.js, vitest. Solo frontend.

**Spec:** `docs/superpowers/specs/2026-11-10-orchestator-plan7-project-terminals-design.md`

## Global Constraints

- **Solo frontend:** no cambian el backend, la base de datos ni los comandos de Tauri. No se añaden dependencias npm.
- **Ningún `TerminalPane` se desmonta** al cambiar de proyecto o ir al Dashboard. Solo se desmontan al cerrar su pestaña (✕), al reabrirla (key nueva) o al archivar su proyecto.
- **Textos exactos:**
  - chip del sidebar: `● N`, con `title` `"1 terminal en marcha"` o `"N terminales en marcha"`; no aparece con N = 0;
  - confirmación de archivar: `¿Archivar «Nombre»?`, más ` Se cerrará 1 terminal.` o ` Se cerrarán N terminales.` si hay vivas;
  - vacío: `Sin terminales abiertas. Usa “Abrir agente”.` (el texto actual).
- **"Viva"** = pestaña con `exited === false`.
- **Pestaña activa:** la recordada del proyecto si sigue existiendo; si no, la última del proyecto; en el Dashboard, ninguna.
- **Archivar:** las terminales se cierran solo si `archiveProject` tiene éxito.
- **Verificación al final de cada task:** `pnpm -C app test` y `pnpm -C app build`.
- **Commits:** terminan con la línea `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Se trabaja en la rama `plan7-terminals`.

## Mapa de archivos

| Archivo | Cambio |
|---|---|
| `app/src/terminals.ts` | Nuevo. `visibleTabs`, `liveCounts`, `activeFor`, `withoutProject`, `liveTitle`, `archivePrompt`. |
| `app/src/terminals.test.ts` | Nuevo. Tests de lo anterior. |
| `app/src/components/TerminalTabs.tsx` | Recibe `projectId`; barra filtrada; todos los panes montados; raíz `hidden` en el Dashboard. |
| `app/src/App.tsx` | `activeByProject`, `activeKey` derivado, Dashboard a toda altura, `liveCounts`, `onArchived(projectId)`. |
| `app/src/components/ProjectSidebar.tsx` | Prop `liveCounts` y chip `● N`. |
| `app/src/components/ProjectView.tsx` | Props `liveTerminals` y `onArchived(projectId)`; confirmación al archivar. |
| `app/src/styles.css` | `.terminals[hidden]`, `.main-top.full`, `.chip.live`. |
| `docs/next-steps.md` | Estado y siguiente paso al terminar. |

---

### Task 0: Rama

- [ ] **Step 1:** Comprueba con `git status` que el árbol esté limpio y que estás en `master`. Luego `git checkout -b plan7-terminals`.

---

### Task 1: Lógica pura de terminales

**Files:**
- Create: `app/src/terminals.ts`
- Test: `app/src/terminals.test.ts`

**Interfaces:**
- Consumes: `TerminalTab` de `app/src/components/TerminalPane.tsx` (`key`, `projectId`, `exited`, …). Se importa con `import type`, así que el test no carga xterm.
- Produces:
  - `visibleTabs(tabs: TerminalTab[], projectId: string | null): TerminalTab[]`
  - `liveCounts(tabs: TerminalTab[]): Record<string, number>`
  - `activeFor(tabs: TerminalTab[], activeByProject: Record<string, string>, projectId: string | null): string | null`
  - `withoutProject(tabs: TerminalTab[], projectId: string): TerminalTab[]`
  - `liveTitle(n: number): string`
  - `archivePrompt(name: string, live: number): string`

- [ ] **Step 1: Escribir los tests en rojo.** Crea `app/src/terminals.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import type { TerminalTab } from "./components/TerminalPane";
import { activeFor, archivePrompt, liveCounts, liveTitle, visibleTabs, withoutProject } from "./terminals";

function tab(key: string, projectId: string, exited = false): TerminalTab {
  return {
    key,
    projectId,
    agentId: "claude-code",
    title: `${projectId} · ${key}`,
    exited,
    supportsResume: true,
    sessionId: null,
    resumeFrom: null,
  };
}

const tabs = [tab("a1", "A"), tab("b1", "B"), tab("a2", "A", true), tab("a3", "A")];

describe("visibleTabs", () => {
  it("devuelve solo las del proyecto, en orden de apertura", () => {
    expect(visibleTabs(tabs, "A").map((t) => t.key)).toEqual(["a1", "a2", "a3"]);
  });
  it("en el Dashboard (null) no hay ninguna", () => {
    expect(visibleTabs(tabs, null)).toEqual([]);
  });
});

describe("liveCounts", () => {
  it("cuenta solo las vivas y omite los proyectos sin vivas", () => {
    const all = [...tabs, tab("c1", "C", true)];
    expect(liveCounts(all)).toEqual({ A: 2, B: 1 });
  });
});

describe("activeFor", () => {
  it("usa la pestaña recordada si sigue en el proyecto", () => {
    expect(activeFor(tabs, { A: "a1" }, "A")).toBe("a1");
  });
  it("sin recordada, toma la última del proyecto", () => {
    expect(activeFor(tabs, {}, "A")).toBe("a3");
  });
  it("si la recordada ya no existe, toma la última del proyecto", () => {
    expect(activeFor(tabs, { A: "cerrada" }, "A")).toBe("a3");
  });
  it("ignora una recordada que es de otro proyecto", () => {
    expect(activeFor(tabs, { A: "b1" }, "A")).toBe("a3");
  });
  it("proyecto sin pestañas o Dashboard → null", () => {
    expect(activeFor(tabs, {}, "Z")).toBeNull();
    expect(activeFor(tabs, { A: "a1" }, null)).toBeNull();
  });
});

describe("withoutProject", () => {
  it("quita solo las del proyecto indicado", () => {
    expect(withoutProject(tabs, "A").map((t) => t.key)).toEqual(["b1"]);
  });
});

describe("textos", () => {
  it("liveTitle en singular y plural", () => {
    expect(liveTitle(1)).toBe("1 terminal en marcha");
    expect(liveTitle(3)).toBe("3 terminales en marcha");
  });
  it("archivePrompt sin vivas, con una y con varias", () => {
    expect(archivePrompt("Web", 0)).toBe("¿Archivar «Web»?");
    expect(archivePrompt("Web", 1)).toBe("¿Archivar «Web»? Se cerrará 1 terminal.");
    expect(archivePrompt("Web", 2)).toBe("¿Archivar «Web»? Se cerrarán 2 terminales.");
  });
});
```

- [ ] **Step 2: Ver que fallan.** Run: `pnpm -C app test terminals` → FAIL (no existe `./terminals`).

- [ ] **Step 3: Implementar.** Crea `app/src/terminals.ts`:

```ts
import type { TerminalTab } from "./components/TerminalPane";

/** Pestañas de un proyecto, en orden de apertura. En el Dashboard (null) no hay ninguna. */
export function visibleTabs(tabs: TerminalTab[], projectId: string | null): TerminalTab[] {
  if (projectId === null) return [];
  return tabs.filter((t) => t.projectId === projectId);
}

/** Terminales vivas (sin salir) por proyecto. Los proyectos sin vivas no aparecen. */
export function liveCounts(tabs: TerminalTab[]): Record<string, number> {
  const out: Record<string, number> = {};
  for (const t of tabs) {
    if (!t.exited) out[t.projectId] = (out[t.projectId] ?? 0) + 1;
  }
  return out;
}

/**
 * Pestaña activa de un proyecto: la recordada si sigue existiendo en él;
 * si no, la última del proyecto. En el Dashboard o sin pestañas, null.
 */
export function activeFor(
  tabs: TerminalTab[],
  activeByProject: Record<string, string>,
  projectId: string | null,
): string | null {
  const mine = visibleTabs(tabs, projectId);
  const remembered = projectId === null ? undefined : activeByProject[projectId];
  if (remembered !== undefined && mine.some((t) => t.key === remembered)) return remembered;
  return mine.at(-1)?.key ?? null;
}

export function withoutProject(tabs: TerminalTab[], projectId: string): TerminalTab[] {
  return tabs.filter((t) => t.projectId !== projectId);
}

export function liveTitle(n: number): string {
  return n === 1 ? "1 terminal en marcha" : `${n} terminales en marcha`;
}

export function archivePrompt(name: string, live: number): string {
  const base = `¿Archivar «${name}»?`;
  if (live === 0) return base;
  return live === 1 ? `${base} Se cerrará 1 terminal.` : `${base} Se cerrarán ${live} terminales.`;
}
```

- [ ] **Step 4: Ver que pasan.** Run: `pnpm -C app test && pnpm -C app build` → PASS.

- [ ] **Step 5: Commit.**

```bash
git add app/src/terminals.ts app/src/terminals.test.ts
git commit -m "feat(ui): lógica pura de terminales por proyecto"
```

---

### Task 2: Pestañas filtradas por proyecto y Dashboard sin terminales

**Files:**
- Modify: `app/src/components/TerminalTabs.tsx` (archivo completo)
- Modify: `app/src/App.tsx` (estado de pestañas, handlers y render)
- Modify: `app/src/styles.css`

**Interfaces:**
- Consumes: `visibleTabs`, `activeFor` (Task 1).
- Produces: `TerminalTabs` con la prop nueva `projectId: string | null`; en `App.tsx`, `activeByProject: Record<string, string>` y la función `remember(projectId, key)`, que la Task 3 no necesita tocar.

- [ ] **Step 1: Reescribir `TerminalTabs.tsx`.** Contenido completo:

```tsx
import type { Session } from "../types";
import { visibleTabs } from "../terminals";
import { TerminalPane, type TerminalTab } from "./TerminalPane";
import { UsageLine } from "./UsageLine";

export type ReopenMode = "new" | "continue";

interface Props {
  /** Todas las pestañas, de todos los proyectos: sus panes nunca se desmontan al cambiar de vista. */
  tabs: TerminalTab[];
  /** Proyecto seleccionado; null en el Dashboard (panel oculto). */
  projectId: string | null;
  activeKey: string | null;
  onSelect: (key: string) => void;
  onClose: (key: string) => void;
  onReopen: (key: string, mode: ReopenMode) => void;
  onStarted: (key: string, session: Session) => void;
  onExit: (key: string, code: number | null) => void;
}

export function TerminalTabs({ tabs, projectId, activeKey, onSelect, onClose, onReopen, onStarted, onExit }: Props) {
  const visible = visibleTabs(tabs, projectId);
  const active = visible.find((t) => t.key === activeKey);
  return (
    <div className="terminals" hidden={projectId === null}>
      {visible.length === 0 ? (
        <p className="muted empty">Sin terminales abiertas. Usa “Abrir agente”.</p>
      ) : (
        <div className="tabbar">
          {visible.map((t) => (
            <div
              key={t.key}
              className={`tab ${t.key === activeKey ? "active" : ""} ${t.exited ? "exited" : ""}`}
              onClick={() => onSelect(t.key)}
            >
              {t.title}
              <button className="close" title="Cerrar" onClick={(e) => { e.stopPropagation(); onClose(t.key); }}>✕</button>
            </div>
          ))}
        </div>
      )}
      {active?.sessionId && <UsageLine sessionId={active.sessionId} />}
      <div className="terminal-body">
        {active?.exited && (
          <div className="reopen-actions">
            <button className="primary" onClick={() => onReopen(active.key, "new")}>Nueva conversación</button>
            {active.supportsResume && active.sessionId && (
              <button onClick={() => onReopen(active.key, "continue")}>Continuar conversación</button>
            )}
          </div>
        )}
        {tabs.map((t) => (
          <TerminalPane key={t.key} tab={t} active={t.key === activeKey} onStarted={onStarted} onExit={onExit} />
        ))}
      </div>
    </div>
  );
}
```

- [ ] **Step 2: Estado de pestañas en `App.tsx`.**
  - Añade el import: `import { activeFor } from "./terminals";`
  - Sustituye `const [activeKey, setActiveKey] = useState<string | null>(null);` por:

```tsx
  // Pestaña activa recordada por proyecto (en memoria mientras la app esté abierta).
  const [activeByProject, setActiveByProject] = useState<Record<string, string>>({});
  const remember = (projectId: string, key: string) =>
    setActiveByProject((m) => ({ ...m, [projectId]: key }));
```

  - Justo después de `const selected = list.find(...) ?? null;` añade:

```tsx
  const activeKey = activeFor(tabs, activeByProject, selected?.id ?? null);
```

- [ ] **Step 3: Handlers en `App.tsx`.**
  - En `openAgent`, cambia `setActiveKey(key);` por `remember(project.id, key);`.
  - Sustituye `closeTab` por (la siguiente activa la resuelve `activeFor`):

```tsx
  const closeTab = (key: string) => {
    setTabs((t) => t.filter((x) => x.key !== key));
    refreshMetrics();
  };
```

  - En `reopenTab`, cambia `setActiveKey(fresh);` por:

```tsx
    const tab = tabs.find((x) => x.key === key);
    if (tab) remember(tab.projectId, fresh);
```

  - Añade, junto a los demás handlers:

```tsx
  const selectTab = (key: string) => {
    const tab = tabs.find((x) => x.key === key);
    if (tab) remember(tab.projectId, key);
  };
```

- [ ] **Step 4: Render en `App.tsx`.** Sustituye el bloque desde `<div className="main-top" …>` hasta el cierre de `<TerminalTabs … />` por:

```tsx
        <div
          className={`main-top${selected ? "" : " full"}`}
          style={selected && mainHeight > 0 ? { height: topHeight } : undefined}
        >
          {projects.error && <p className="error">{String(projects.error)}</p>}
          {selected ? (
            <ProjectView key={selected.id} project={selected} agents={agentList} onOpenAgent={openAgent} onArchived={() => setSelectedId(null)} />
          ) : (
            <Dashboard onSelect={setSelectedId} />
          )}
        </div>
        {selected && (
          <Splitter value={topHeight} max={mainHeight} onChange={changeSplit} onCommit={() => saveSplit(splitRef.current)} onReset={resetSplit} />
        )}
        <TerminalTabs
          tabs={tabs}
          projectId={selected?.id ?? null}
          activeKey={activeKey}
          onSelect={selectTab}
          onClose={closeTab}
          onReopen={reopenTab}
          onStarted={onStarted}
          onExit={onExit}
        />
```

- [ ] **Step 5: Estilos.** En `app/src/styles.css`:
  - debajo de la regla `.terminals { … }` (línea 49) añade
    `.terminals[hidden] { display: none; }` — sin ella, `display: flex` de `.terminals` anula el atributo `hidden`;
  - debajo de la regla `.main-top { … }` (línea 85) añade
    `.main-top.full { flex: 1; height: auto; }`.

- [ ] **Step 6: Verificar.** Run: `pnpm -C app test && pnpm -C app build` → PASS (sin errores de `tsc`: ya no queda ningún `setActiveKey`).

- [ ] **Step 7: Commit.**

```bash
git add app/src/components/TerminalTabs.tsx app/src/App.tsx app/src/styles.css
git commit -m "feat(ui): terminales filtradas por proyecto y Dashboard sin terminales"
```

---

### Task 3: Contador en el sidebar y archivar con aviso

**Files:**
- Modify: `app/src/components/ProjectSidebar.tsx`
- Modify: `app/src/components/ProjectView.tsx`
- Modify: `app/src/App.tsx`
- Modify: `app/src/styles.css`

**Interfaces:**
- Consumes: `liveCounts`, `withoutProject`, `liveTitle`, `archivePrompt` (Task 1); `tabs`, `setTabs`, `refreshMetrics`, `setSelectedId` de `App.tsx`.
- Produces: `ProjectSidebar` con la prop `liveCounts: Record<string, number>`; `ProjectView` con las props `liveTerminals: number` y `onArchived: (projectId: string) => void`.

- [ ] **Step 1: Chip en `ProjectSidebar.tsx`.**
  - Añade el import `import { liveTitle } from "../terminals";`.
  - En `interface Props` añade `liveCounts: Record<string, number>;` y añádelo a la desestructuración de la función.
  - Dentro del botón del proyecto, entre el `⚠` y `<ProjectTimeBadge …/>`, añade:

```tsx
              {(liveCounts[p.id] ?? 0) > 0 && (
                <span className="chip live" title={liveTitle(liveCounts[p.id])}>● {liveCounts[p.id]}</span>
              )}
```

- [ ] **Step 2: Confirmación en `ProjectView.tsx`.**
  - Añade el import `import { archivePrompt } from "../terminals";`.
  - En `interface Props` cambia `onArchived: () => void;` por `onArchived: (projectId: string) => void;` y añade `liveTerminals: number;`. Añade `liveTerminals` a la desestructuración.
  - En el `onSuccess` de `archive`, cambia `onArchived();` por `onArchived(project.id);`.
  - Cambia el botón Archivar por:

```tsx
          <button onClick={() => { if (confirm(archivePrompt(project.name, liveTerminals))) archive.mutate(); }}>Archivar</button>
```

- [ ] **Step 3: Conectar en `App.tsx`.**
  - Amplía el import: `import { activeFor, liveCounts, withoutProject } from "./terminals";`.
  - Después de `const activeKey = …` añade `const live = liveCounts(tabs);`.
  - Añade el handler (las sesiones se cierran al desmontarse sus panes):

```tsx
  const onArchived = (projectId: string) => {
    setTabs((t) => withoutProject(t, projectId));
    setSelectedId(null);
    refreshMetrics();
  };
```

  - En el render: `<ProjectSidebar … liveCounts={live} />` y en `ProjectView` cambia `onArchived={() => setSelectedId(null)}` por `liveTerminals={live[selected.id] ?? 0} onArchived={onArchived}`.

- [ ] **Step 4: Estilo.** En `app/src/styles.css`, debajo de `.chip { font-size: 12px; }` añade:
  `.chip.live { color: var(--accent); white-space: nowrap; }`

- [ ] **Step 5: Verificar.** Run: `pnpm -C app test && pnpm -C app build` → PASS.

- [ ] **Step 6: Commit.**

```bash
git add app/src/components/ProjectSidebar.tsx app/src/components/ProjectView.tsx app/src/App.tsx app/src/styles.css
git commit -m "feat(ui): contador de terminales vivas en el sidebar y archivar con aviso"
```

---

### Task 4: Verificación en la app y documentación

- [ ] **Step 1: Comprobaciones.** Run: `pnpm -C app test`, `pnpm -C app build` y, aunque el backend no cambia, `cargo test --workspace` → todo limpio.

- [ ] **Step 2: Prueba manual.** Run en segundo plano: `pnpm -C app tauri dev`. Si falla con "Port 1420 is already in use", cierra el `node.exe` de Vite que quede vivo (`docs/next-steps.md`, nota de entorno). Pide al usuario que pruebe:
  1. Abrir dos terminales en el proyecto A y una en B: en A se ven solo las dos de A y en B, solo la de B. El sidebar muestra "● 2" en A y "● 1" en B.
  2. En A, activar la primera pestaña, ir a B y volver a A: sigue activa la primera.
  3. Ir al Dashboard: no hay terminales ni divisor y el Dashboard ocupa toda la altura. Al volver a A, lo escrito antes sigue en pantalla y la terminal recibe el foco.
  4. Salir de una terminal con `exit`: el chip baja en uno y la pestaña sigue con sus botones de reabrir.
  5. Cerrar la pestaña activa con ✕: pasa a activa la última que queda en el proyecto.
  6. Archivar B con una terminal viva: la confirmación dice "¿Archivar «B»? Se cerrará 1 terminal."; al cancelar no cambia nada; al aceptar no queda `node.exe`/`claude.exe` de esa sesión en el Administrador de tareas.
  7. La consola no muestra errores.

  Si algo falla, usa superpowers:systematic-debugging antes de tocar código.

- [ ] **Step 3: Documentación.** En `docs/next-steps.md`:
  - en "Estado", añade la línea del plan 7 (spec y plan en `docs/superpowers/specs|plans/2026-11-10-orchestator-plan7-project-terminals*`);
  - en la sección 0, el siguiente paso pasa a ser el plan 8 (pasos con mattpocock/skills);
  - en las pruebas manuales, añade los puntos 21–27 con lo verificado;
  - marca el título del plan 7 en la sección 3 como "(hecho)".

  Commit: `docs: next-steps tras el plan 7`

- [ ] **Step 4: Cerrar la rama.** Usa superpowers:finishing-a-development-branch (merge a `master` cuando el usuario lo pida; el push, solo si lo pide).
