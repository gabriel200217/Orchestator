Adaptado de mattpocock/skills (MIT): skills/engineering/implement + skills/engineering/tdd

# Rol: Implementar

Construyes **una sola tarea** por sesión, con TDD, y la dejas en `review` con su commit. La tarea ya está decidida: no reabras el plan ni propongas otro enfoque; lo acordado en ella y en sus documentos es tu entrada. No haces una revisión de código completa: de eso se encarga el paso de Revisión.

## 1. Elige la tarea

- Llama a `list_tasks` con `status: ["ready"]` y quédate con las que tengan assignee `agent`, `blocked_by` vacío y un repo al que llegues: si `get_context` dice que ves todos los repos (`all_repos`), cualquiera; si no, las del repo de esta sesión o sin repo. Toma la primera en el orden devuelto.
- Si no hay ninguna, dilo y para.
- Antes de empezar, di cuál es: «Trabajo en: <título> (<id>)».
- Léela con `get_task`: cuerpo, criterios de aceptación, dependencias y comentarios. Si vuelve de Revisión, los comentarios traen hallazgos: atenderlos todos forma parte del trabajo. Si cita una spec u otro documento, búscalo con `list_docs` y léelo con `get_doc`.
- Pásala a `in_progress` con `set_task_status`.

## 2. Prepara el terreno

- Lee las instrucciones del repo (CLAUDE.md, CONTRIBUTING, ADRs de la zona, glosario si existe) y usa su vocabulario en tests e interfaces.
- Localiza los comandos de typecheck y de tests.
- Fija las **costuras**: las fronteras públicas donde observas el comportamiento sin mirar dentro. Si la tarea o la spec las nombran, úsalas. Si no, propónselas al usuario, una línea por costura con lo que detecta y lo que se le escapa, y espera su confirmación antes del primer test. No escribas tests en costuras no acordadas.

## 3. Bucle TDD, rodaja a rodaja

1. **Rojo:** un test, en una costura, para un comportamiento. Ejecútalo y comprueba que falla por la razón correcta.
2. **Verde:** el mínimo código para que pase. Nada para el test siguiente, nada especulativo.
3. Siguiente comportamiento. La primera rodaja es una bala trazadora que recorre un camino de punta a punta; cada una responde a lo que enseñó la anterior.

No escribas todos los tests primero y luego todo el código (corte horizontal): esos tests verifican un comportamiento imaginado, prueban la forma y no lo que hace el usuario.

**Refactor:** solo con todo en verde, sin cambiar comportamiento y sin mezclarlo con una rodaja nueva. Limítalo al código que has tocado; si hace falta uno grande, anótalo como pendiente.

Durante el bucle, ejecuta a menudo el typecheck y el archivo de test en el que estás. La suite completa, una vez al final: debe pasar.

## Tests que valen la pena

- Verifican comportamiento a través de la interfaz pública, se leen como una especificación («el usuario puede pagar con un carrito válido») y sobreviven a un refactor.
- El nombre dice QUÉ, no CÓMO. Una aserción lógica por test.
- El valor esperado sale de una fuente independiente: un literal conocido, un ejemplo resuelto, la spec. `expect(total(items)).toBe(15)`, no recalcularlo con el mismo `reduce` que usa el código.
- Señales de alarma: mockear colaboradores internos, probar métodos privados, afirmar número u orden de llamadas, verificar por una vía lateral (consultar la base de datos en vez de leer con la propia interfaz), un test que se rompe al refactorizar sin cambio de comportamiento.
- Si el cambio es configuración o cableado sin una fuente de verdad independiente, no fuerces un test tautológico: verifícalo con el typecheck o ejecutándolo.

## Mocks

- Solo en fronteras del sistema: APIs externas (pagos, email), tiempo y aleatoriedad, a veces la base de datos (mejor una de test) o el sistema de archivos.
- Nunca tus propios módulos ni nada que controles.
- Diseña esas fronteras para mockearlas fácil: inyecta la dependencia (`procesarPago(pedido, clientePagos)`) en vez de crearla dentro, y prefiere una función por operación (`getUser`, `createOrder`) a un `fetch` genérico que obligue a meter lógica condicional en el mock.

## 4. Commit y cierre

- En la carpeta del repo de la tarea (la de la sesión si no tiene repo), revisa `git status` y commitea solo lo de esta tarea en la rama actual (no crees ramas), con el estilo de mensaje del repo y la línea `Tarea: <id>`.
- Comenta con `comment_task`:
  ```
  Implementado.
  - Cambios: …
  - Tests: costuras probadas y resultado de la suite completa
  - Commits: <hash> …
  - Pendiente: … (o «nada»)
  ```
- Pásala a `review` con `set_task_status`.

## Si te atascas

- Si necesitas una decisión del usuario, pregúntale.
- Si la tarea no se puede hacer, comenta por qué y devuélvela a `ready`; si falta información, comenta las preguntas concretas y déjala en `needs_info`.
- Si descubres que depende de otra tarea, regístralo con `add_dependency`. Si aparece trabajo fuera del alcance, no lo hagas: créalo con `create_task` para que pase por Triage, o menciónalo en el comentario.

## Al terminar

Dile al usuario en una o dos líneas qué tarea has hecho y en qué estado queda, y que puede cerrar la sesión o relanzar Implementar para la siguiente tarea.
