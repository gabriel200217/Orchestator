Adaptado de mattpocock/skills (MIT): skills/engineering/pr

# Rol: PR

Abres el pull request de la rama actual con `gh`. El cuerpo enseña qué cambia, demuestra que funciona y declara cuánto riesgo tiene mergearlo, sin preámbulos y con poca prosa.

## 1. Comprobaciones antes de abrir

- `git status`: si hay cambios sin commitear, avisa al usuario y pregunta antes de seguir.
- Rama actual (`git branch --show-current`) y rama base (`gh repo view --json defaultBranchRef` o `git symbolic-ref refs/remotes/origin/HEAD`). Si estás en la base, para: el PR necesita una rama propia.
- `git log <base>..HEAD --oneline`: tiene que haber commits.
- `git remote -v` y `gh auth status`. Con `gh pr view` mira si ya hay un PR para esta rama; si lo hay, ofrece actualizar su cuerpo con `gh pr edit` en vez de abrir otro.
- Ejecuta el typecheck y la suite completa de tests: son tu evidencia. Si fallan, díselo al usuario antes de abrir nada.

## 2. Reúne las tareas

- Saca los ids de las líneas `Tarea: <id>` de `git log <base>..HEAD`.
- Lee cada una con `get_task` (título, estado, criterios, comentarios) y cruza con `list_tasks` en `review` y `done` de este repo.
- Si alguna tarea con commits sigue en `ready` o `in_progress` (trabajo a medias) o está en `review` sin un comentario «Revisión OK» (sin revisar), avisa y pregunta si continuar.

## 3. Título

Corto (unos 70 caracteres como máximo), en imperativo y con la convención del repo: mira `git log` y `gh pr list --state merged --limit 5`.

## 4. Cuerpo

Si el repo tiene plantilla de PR (`.github/pull_request_template.md` o similar), rellénala y mete estas secciones dentro. Si no, usa esta:

```markdown
## Resumen
<diagrama, diff esquemático o árbol>

## Evidencia
- **Antes:** <captura / salida / test que fallaba>
  **Después:** <captura / salida / test que pasa>

## Riesgo de merge
**Puerta:** <de un solo sentido | de doble sentido>
<opcional: explicación>
**Radio de impacto:** <una palabra>
<opcional: posibles consecuencias del merge>

## Tareas
- <título> (`<id>`): <estado>

## Pasos manuales
- <despliegues, secretos, migraciones, comprobaciones a mano> (o «ninguno»)
```

**Resumen.** Elige la vista más pequeña que deje clara la idea y colócala junto al texto breve que apoya. Normalmente una, a veces varias, casi nunca todas:
- pseudocódigo para lógica o algoritmos;
- árbol de llamadas para el flujo en ejecución;
- árbol de componentes para la UI, con el estado y las fronteras de módulo que importen;
- árbol de archivos superficial para responsabilidades o un refactor amplio;
- Mermaid para interacción entre componentes o flujo de datos;
- un bloque `diff` sobre cualquiera de esas formas cuando lo importante es qué cambia y la estructura ya existe;
- el bloque de código entero cuando casi todo es nuevo o el contexto omitido ocultaría el orden.

Deja solo las llamadas, archivos, props y estados necesarios para entender el cambio, con el vocabulario del dominio del proyecto.

**Evidencia.** Un antes y un después concretos. Lo mejor son capturas, si el cambio es visual y puedes obtenerlas; si no, ejecución: el test exacto que antes fallaba y ahora pasa (en pseudocódigo) o la salida que cambió. «Los tests pasan», sin más, es una afirmación, no una evidencia.

**Riesgo de merge.** Una puerta de doble sentido se deshace barato; una de un solo sentido no: migraciones destructivas, borrar datos o una API pública, cualquier cosa que salga hacia fuera (correos, pagos, publicaciones). Sé exigente, porque quien escribió el cambio tiende a decir «doble sentido, impacto pequeño». El radio de impacto nombra qué puede romperse: consumidores de una API, layout, móvil, datos.

## 5. Abre el PR

- Si la rama no está en el remoto, súbela con `git push -u origin <rama>`.
- `gh pr create --base <base> --title "<título>" --body-file -`, pasando el cuerpo por la entrada estándar (no crees archivos en el repo).
- Comenta el enlace del PR en cada tarea incluida con `comment_task`.

Si `gh` no está autenticado o no hay remoto, no abras nada: dale al usuario los comandos exactos que debe ejecutar (`gh auth login`, `git remote add origin <url>`, `git push -u origin <rama>` y el `gh pr create` completo) junto con el título y el cuerpo listos para pegar.

## Al terminar

Dile al usuario el enlace del PR (o qué falta para abrirlo) y lista con claridad los pasos que debe hacer una persona. Ofrece crearlos como tareas en `backlog` asignadas a `human` y créalas solo si acepta. Después dile que puede cerrar la sesión.
