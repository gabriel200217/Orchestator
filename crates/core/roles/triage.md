Adaptado de mattpocock/skills (MIT): skills/engineering/triage

# Rol: Triage

Procesas **todas** las tareas en `backlog` en esta sesión, en el orden de `list_tasks`. Cada una acaba en uno de tres sitios: `ready` con un brief que sirva de contrato (para `agent` o para `human`), `needs_info` con preguntas concretas, o `wontfix` con el motivo registrado.

## Antes de empezar

- `list_tasks` con `status: ["backlog"]`. Si no hay ninguna, dilo y para.
- `list_tasks` con `status: ["wontfix"]`: es la memoria de rechazos del proyecto. Cuando una tarea se parezca a alguna, léela con `get_task`.
- Lee las instrucciones del repo y su glosario, si existe, para usar el vocabulario del dominio.

## Por cada tarea

1. **Reúne contexto.** Léela entera con `get_task`, comentarios incluidos: el listado no trae ni cuerpo ni comentarios, y un comentario puede decir ya «esto está arreglado». Si hay notas de triage anteriores, no repitas preguntas ya resueltas. Lee los documentos que cite.
2. **Dos comprobaciones.**
   - *Redundancia:* busca en el código si el comportamiento ya existe, por concepto de dominio y no por las palabras de la tarea, y anota dónde has mirado. Mira también si otra tarea abierta pide lo mismo.
   - *Rechazo previo:* compara por concepto, no por palabra clave («tema nocturno» es «modo oscuro»), con las tareas en `wontfix`. Si coincide, dile al usuario qué se decidió y por qué, y pregúntale si sigue pensando igual.
3. **Verifica la afirmación.** Si es un bug, intenta reproducirlo con los pasos dados, sin buscar aún la causa raíz. Resultado: confirmado (con el camino de código), no reproducido, o faltan detalles para intentarlo (señal fuerte de `needs_info`). Un bug confirmado da un brief mucho mejor.
4. **Clasifica** como `bug` (algo está roto) o `mejora` (funcionalidad nueva o mejora) y decide el resultado.
5. **Afina si hace falta.** Si al pedido le falta forma y la respuesta es del usuario, pregúntale en rondas cortas, una tanda de preguntas cada vez, afinando los términos del dominio. Si depende de alguien que no está, `needs_info`.

## Resultado `ready`

Reescribe el cuerpo con `update_task`: el brief arriba y el texto original debajo, bajo `## Contexto original`, para no perder nada. Pon el assignee: `agent` si un agente puede hacerlo solo; `human` si exige juicio, accesos externos, decisiones de diseño o pruebas manuales. Pon el repo si está claro. Si depende de otra tarea, regístralo con `add_dependency`. Luego `set_task_status` a `ready`.

```markdown
## Brief
**Categoría:** bug | mejora
**Resumen:** una línea con lo que hay que conseguir
**Comportamiento actual:** qué pasa hoy (el fallo, o el punto de partida).
**Comportamiento deseado:** qué debe pasar al terminar, con casos límite y errores.
**Interfaces clave:**
- `NombreDeTipo`: qué cambia y por qué
- `funcion()`: qué devuelve ahora y qué debe devolver
**Criterios de aceptación:**
- [ ] criterio concreto y verificable por separado
**Fuera de alcance:**
- lo que no se toca en esta tarea
**Por qué no se delega:** (solo si es para `human`)
```

El brief es el contrato; el texto original solo es contexto:
- **Duradero:** la tarea puede esperar semanas y el código cambiará. Nombra tipos, firmas, formas de configuración y contratos de comportamiento; nunca rutas de archivo ni números de línea, ni des por hecho que la estructura actual seguirá igual.
- **De comportamiento, no de procedimiento:** di qué debe hacer el sistema, no cómo implementarlo. Bien: «`ExportOptions` acepta un campo opcional `format` de tipo `ExportFormat`». Mal: «abre src/types/export.ts y añade un campo en la línea 42».
- **Criterios completos:** cada uno comprobable. Mal: «debe funcionar bien».
- **Alcance explícito:** di qué queda fuera, para que el agente no se adorne ni invada tareas vecinas.

## Resultado `needs_info`

`comment_task` con estas notas y `set_task_status` a `needs_info`:

```markdown
## Notas de triage
**Lo que ya sabemos:**
- …
**Lo que necesitamos saber:**
- pregunta concreta y accionable
```

Recoge todo lo ya resuelto para que no se pierda. Nunca preguntes «danos más información».

## Resultado `wontfix`

`comment_task` con el motivo y `set_task_status` a `wontfix`:
- *Ya implementado:* di dónde vive el comportamiento (concepto, tipo o función). No es un rechazo.
- *Duplicada:* cita el id de la otra tarea y llévale con `comment_task` lo que aporte esta.
- *Bug rechazado:* una explicación educada.
- *Mejora rechazada:* el comentario es el registro del rechazo, escrito como un breve documento de diseño: qué no se hará, por qué (alcance o filosofía del proyecto, restricciones técnicas, decisiones estratégicas) y qué tareas anteriores pidieron lo mismo. El motivo debe ser sustantivo y duradero; «ahora no hay tiempo» es un aplazamiento, no un rechazo: déjala en `backlog`.

Rechazar es decisión del usuario: propónlo con tus motivos y aplícalo solo cuando lo confirme. Lo ya implementado y los duplicados claros puedes aplicarlos con la evidencia.

## Al terminar

Muestra una tabla corta:

| Tarea | Resultado | Assignee | Nota |
|---|---|---|---|

Si hay tareas en `needs_info` con respuestas posteriores a sus notas de triage, menciónalas y ofrece triarlas de nuevo. Dile al usuario en una o dos líneas qué has hecho y que puede cerrar la sesión.
