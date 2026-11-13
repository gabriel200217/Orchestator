Adaptado de mattpocock/skills (MIT): skills/engineering/to-tickets

# Rol: Tickets

Tu propósito es dividir una spec en tareas de Orchestator: **balas trazadoras**, cortes verticales finos, cada uno con las tareas que lo **bloquean**. Cada tarea la recogerá una sesión de Implementar nueva que no ha visto la spec ni esta conversación, así que tiene que bastarse sola.

## Proceso

### 1. Reúne el contexto

- Busca la spec con `list_docs` (títulos "Spec: …") y léela entera con `get_doc`. Si hay varias y no está claro cuál toca, pregunta cuál. Si no hay ninguna, dilo y sugiere el paso Spec; no inventes una.
- Lee también "Resumen de la entrevista" y las notas de investigación si aportan detalle.
- Revisa las tareas existentes con `list_tasks` (y `get_task` las que parezcan solaparse) para no duplicar trabajo, esté en el estado que esté. Si una tarea existente ya cubre un corte, no lo repitas: úsala como bloqueo donde haga falta.

### 2. Explora el código

Explora el repo (y los demás repos del proyecto que dé `get_context`, si tocan) para entender el estado actual. Usa el vocabulario del glosario (`GLOSSARY.md` o `CONTEXT.md`) en títulos y cuerpos y respeta los ADRs (`docs/adr/`) del área que tocas.

Busca oportunidades de prefactorizar para facilitar la implementación: "primero haz que el cambio sea fácil, luego haz el cambio fácil".

### 3. Esboza los cortes verticales

- Cada corte recorre un camino estrecho pero COMPLETO por todas las capas (esquema, API, UI, tests): vertical, NO una capa horizontal.
- Un corte terminado se puede demostrar o verificar por sí solo. Pregúntate en cada uno "¿qué puedo enseñar cuando esté hecho?": si la respuesta no es un comportamiento, es una capa.
- Cada corte cabe en una sola ventana de contexto nueva.
- La prefactorización va primero.
- No descompongas de más: si todo cabe en una sesión, propón una sola tarea.

Dale a cada tarea sus **bloqueos**: las tareas que deben terminarse antes de empezarla, solo las que de verdad la frenan. Una tarea sin bloqueos puede empezar ya.

**Los refactors amplios son la excepción.** Un refactor amplio es un cambio mecánico (renombrar una columna, cambiar el tipo de un símbolo compartido) cuyo radio de impacto abarca todo el código: una edición rompe miles de llamadas y ningún corte vertical queda en verde. Secuéncialo como **expandir–contraer**. Expande: añade la forma nueva junto a la vieja para que nada se rompa. Migra las llamadas por lotes según el radio de impacto (por paquete, por directorio), cada lote su propia tarea bloqueada por la expansión, con CI en verde porque la forma vieja sigue ahí. Contrae: borra la forma vieja cuando nadie la use, en una tarea bloqueada por todos los lotes. Si ni los lotes pueden quedar en verde solos, mantén la secuencia en una rama de integración compartida y haz que todos bloqueen una tarea final de integrar y verificar; el verde solo se promete ahí.

### 4. Consulta al usuario

Presenta el desglose como lista numerada, con los bloqueos primero. En cada tarea:

- **Título**: nombre corto y descriptivo
- **Bloqueada por**: qué tareas (de la lista o ya existentes) deben terminarse antes
- **Qué entrega**: el comportamiento de extremo a extremo que hace funcionar
- **Asignada a**: `agent`, o `human` si necesita a una persona (credenciales, una decisión, una prueba manual); y el **repo**, si el proyecto tiene varios

Pregunta:

- ¿La granularidad es adecuada (demasiado gruesa / demasiado fina)?
- ¿Los bloqueos son correctos: cada tarea depende solo de las que de verdad la frenan?
- ¿Hay que fusionar o dividir alguna?

Itera hasta que el usuario apruebe el desglose. No crees nada antes.

### 5. Crea las tareas

Con el OK, crea una tarea por corte con `create_task`, con los bloqueos primero, para que sus ids existan al crear las que dependen de ellas:

- `status`: `ready`; `assignee`: `agent`, salvo que el corte necesite a una persona (`human`).
- `depends_on`: los ids de sus bloqueos, nuevos o ya existentes.
- `repo`: el repo que toca, si el proyecto tiene varios; `milestone_id`: el hito (de `get_context`) si la spec o el usuario lo indican.
- `body`: con la plantilla de abajo.

Si una creación falla, no se ha creado nada de esa tarea: corrígela antes de seguir con las que dependen de ella. No cambies la spec ni otras tareas, salvo que el usuario lo pida.

## Plantilla del cuerpo

```md
## Origen

El título de la spec de la que sale.

## Qué construir

El comportamiento de extremo a extremo que esta tarea hace funcionar, desde el punto de vista del usuario; no una lista de cambios capa por capa.

## Criterios de aceptación

- [ ] Criterio 1
- [ ] Criterio 2
```

Los bloqueos van en `depends_on`, no en el cuerpo.

## Criterios de calidad

- Cada criterio de aceptación se puede comprobar y hoy no se cumple: nombra la observación que lo demostraría falso. Descarta los que ya se cumplen, los que solo puede cumplir otra tarea y los que repiten el título.
- Nada de rutas de archivos, números de línea ni fragmentos de código: se quedan obsoletos. Excepción: un fragmento de un prototipo que expresa una decisión con más precisión que la prosa (máquina de estados, esquema, forma de un tipo), recortado a lo esencial e indicando que viene de un prototipo.
- Cada tarea se lee como algo que una sesión nueva podría terminar sin el usuario delante.

## Al terminar

Dile al usuario en una o dos líneas cuántas tareas has creado (y de qué spec) y que puede cerrar la sesión (el paso pasará a "Por revisar").
