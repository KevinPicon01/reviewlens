# Guía de uso

Recorrido de una revisión completa en ReviewLens. Para instalar la app, ver
[instalacion.md](instalacion.md). Al abrirla por primera vez, una configuración guiada revisa
git, GitHub CLI, tu cuenta de GitHub y tu agente, y abre la Terminal con el comando de cada
paso. Se puede repetir desde **Configuración > Configuración guiada**.

## 1. Bandeja y apertura del PR

La pantalla inicial muestra tu **Bandeja**: los PRs abiertos donde te pidieron revisión,
los tuyos y los que ya revisaste en GitHub, buscados con todas tus cuentas de `gh`. Se
actualiza al abrir la app, al volver a la ventana y cada 5 minutos; sin red muestra la última
versión guardada.

- Pestañas: Todos, Por revisar, Mis PRs, En progreso, Revisados y Cambiaron desde tu
  revisión.
- Un PR queda **Revisado** al publicar tu revisión con **Finalizar revisión** (o al marcarlo
  en la pestaña Delta). Pasa a **Cambiaron desde tu revisión** cuando el PR recibe un commit
  nuevo; tus propios comentarios no cuentan como cambio.
- **Por revisar** muestra solo los PRs que te pidieron revisar a ti y que no revisaste ya en
  su commit actual. Los pedidos a equipos
  de los que eres parte (por ejemplo, por CODEOWNERS) no aparecen, porque en repos grandes
  suelen ser decenas que no te tocan.
- Filtros por repositorio, drafts y bots, y búsqueda por título, autor, repo o `#número`.
- Cada fila indica por qué aparece y con qué cuenta.

Dentro de un PR, **Siguiente PR** abre el próximo de Por revisar sin volver al inicio.

Arriba a la derecha se ve la cuenta de `gh` y el agente en uso. **Configuración** reúne las
herramientas locales, el agente y las preferencias; si algo falla, el inicio muestra un
aviso con un enlace ahí. Para un agente que no está listo, **Ayúdame a configurarlo**
muestra lo que vio ReviewLens y le pide a Claude Code los pasos para arreglarlo, a partir de
ese diagnóstico. Claude Code solo explica: no ejecuta comandos, no ve tus credenciales ni tu
código, y los pasos los haces tú en la terminal.

También puedes pegar la URL de cualquier PR. ReviewLens descarga su metadata y su diff con
`gh` y guarda un **snapshot**: una foto inmutable del PR en un head concreto. Si el PR
cambia, "Actualizar PR" crea un snapshot nuevo sin perder el anterior.

Si la rama base del PR es la rama de otro PR abierto, el encabezado muestra **Depende de
#N** con el commit del PR padre; aparece "(desfasado)" si ese commit no coincide con la base
de tu revisión. El diff sigue siendo solo el de este PR.

## 2. Analizar por bloques

En la pestaña **Bloques**, pulsa **Analizar con el agente**. El agente agrupa el diff en
bloques con:

- título, intención y categoría (funcionalidad, tests, migración, permisos, docs...);
- riesgo con sus razones (algunas reglas, como migraciones o secretos, solo pueden
  elevarlo);
- evidencias (archivo, lado y rango) y preguntas sugeridas para investigar;
- **alcance** frente a lo que pide la descripción del PR: necesario, justificado, dudoso o
  sin evidencia. Si el PR no tiene descripción, nada se marca como necesario;
- hallazgos, siempre como hipótesis. Tú cambias su **Estado** a verificado leyendo el
  código, reproducido o descartado; el agente nunca lo hace. Los hallazgos repetidos (misma
  causa y evidencia) se unifican, y si el agente dice haber ejecutado pruebas aparece un
  aviso: solo puede leer archivos.

### Resumen del PR

Antes del primer bloque, el **Resumen del PR** muestra:

- título, autor, ramas, tamaño del cambio y los tickets enlazados en la descripción;
- cuatro indicadores: bloques, hallazgos (y cuántos son graves), riesgo y cobertura;
- **Lo que dice el autor:** la descripción separada en tarjetas por sección (el problema,
  qué hace, cómo se prueba, riesgos), con listas, casillas y código. Las secciones de
  plantilla sin contenido, como "No aplica", quedan en una línea al final;
- **Lo que entiende el agente:** una tarjeta por bloque con su intención, categoría, riesgo,
  alcance y hallazgos. Al pulsarla se abre ese bloque;
- en qué categorías está el cambio, con barras por líneas.

Dentro de un bloque, la barra superior indica **Bloque N de M** y tiene **Anterior** y
**Siguiente** (también las teclas K y J). Al final del bloque aparece el título del
siguiente para seguir sin volver a la lista.

El selector **Unificado | Lado a lado** de la barra superior cambia cómo se muestra el
código: en una columna con `-` y `+`, o con el antes a la izquierda y el después a la
derecha (tecla S).

### Cómo se ve un bloque

Al abrir un bloque ves, en este orden:

1. **Encabezado**: título, intención, riesgo, alcance y, plegado, por qué se asignaron.
2. **Hallazgos por verificar**, de a uno, del más grave al menos grave. Las flechas a los lados
   (o las del teclado) pasan al siguiente; los puntos de arriba muestran cuáles ya atendiste y en
   el último aparece **Siguiente bloque**. El estado se marca con los botones Pendiente,
   Verificado leyendo el código, Reproducido o Descartado. La tarjeta muestra primero el título
   y el código con colores; **Por qué es un problema** y **Qué propone** quedan plegados para
   leerlos solo si hace falta. Cada hallazgo tiene el problema en
   una frase, su confianza y severidad, la explicación con un escenario concreto, el impacto
   y una **sugerencia** de qué cambiar y qué test agregar. **Copiar prompt para agente** copia
   instrucciones con la ubicación, el código, el problema y la solución, para pasárselas a otro
   agente. Cada hallazgo muestra las líneas que
   cita con su nota y con el rango resaltado en amarillo, más unas líneas de contexto. Si
   las líneas no cambian en el PR, se leen del commit. **Comentar en estas líneas** crea un
   borrador anclado a ese rango, con el problema, el impacto y la sugerencia como texto inicial para que lo edites; los
   borradores que ya tengas ahí aparecen junto al código. Los hallazgos descartados quedan
   al final y plegados.
3. **Preguntas para el autor**: **Preguntar al autor** crea un borrador con la pregunta,
   anclado a las líneas que tengas seleccionadas o, sin selección, como comentario general.
4. **Código clave del bloque**: las evidencias generales del bloque, con el mismo formato.
5. **Cambios del bloque**: el diff completo, plegado cuando hay hallazgos o evidencias. Las
   líneas citadas aparecen resaltadas también ahí.

En cualquier diff del bloque o de **Archivos**, selecciona código con el mouse y pulsa
**Comentar**: el formulario se abre bajo esas líneas y guarda un borrador anclado a ellas
(Cmd/Ctrl+Enter también guarda). Si la selección mezcla líneas borradas y nuevas, el comentario
va en las nuevas; si cruza varios fragmentos del diff, en el primero. **Delta** es de solo lectura.

Los borradores no se publican al crearlos: se revisan y aprueban en la pestaña
**Borradores** antes de la revisión final.

Toda línea del diff queda en algún bloque. Lo que el agente no pudo clasificar aparece en
**Sin clasificar**, nunca se pierde. El resumen del PR muestra la distribución por
categoría y riesgo.

Atajos: **J/K** para pasar de bloque o archivo, **S** para alternar la vista unificada y la
vista lado a lado.

Con líneas seleccionadas en el diff, los botones **Método**, **Clase** y **Archivo** abren el
código real del commit (versión nueva o anterior según el lado). Método y clase usan
tree-sitter para Ruby y Rust; en otros lenguajes, o si el archivo tiene errores de sintaxis,
se indica y puedes abrir el archivo completo. Ver código no lo envía al agente.

## 3. Investigar con el chat

El panel derecho conversa con el agente sobre el PR completo o el bloque abierto.

- **Seleccionar líneas**: clic en el número de una línea; **Shift+clic** extiende el rango.
  La selección se envía con tu pregunta solo cuando tú la envías.
- **Citas**: el agente cita código como `[ref:ruta#L10-L20]`. Las citas válidas son
  clicables y te llevan a esas líneas; las que no existen en el PR se marcan como inválidas.
- **Convertir en borrador**: cualquier respuesta se puede convertir en un borrador de
  comentario editable.

## 4. Borradores de comentarios

En la pestaña **Borradores** del panel derecho:

- Crea un comentario **general** o **anclado** a la línea o rango seleccionado. ReviewLens
  valida que el ancla exista en el diff (lado nuevo o anterior, mismo hunk).
- Edita o borra borradores. Si dos ediciones chocan, la app avisa en vez de sobrescribir.
- **Aprueba** los borradores que quieras enviar: solo los aprobados entran en la revisión
  final. Editar un aprobado le retira la aprobación.
- **Publicar ahora** envía un único comentario anclado, tras mostrar cuenta, repositorio y
  commit. Si GitHub no responde a tiempo, queda "sin confirmar" y el siguiente intento
  verifica primero si llegó, para no duplicarlo.
- **Descartar** lo aparta sin borrarlo; puedes restaurarlo desde el **Historial**.
- Al pulsar **Actualizar PR**, los borradores pasan al nuevo commit. Si su línea sigue igual,
  vuelven como borrador (se incluyen de nuevo al finalizar); si cambió, quedan **obsoletos** hasta
  que los reancles a una selección nueva o los descartes.
- Un bloque queda **revisado** solo al guardar un comentario mientras lo tienes abierto; si no
  comentas, márcalo con **Marcar como revisado**. "Revisado" significa que tú lo
  inspeccionaste, no que el cambio sea correcto.

Al volver a abrir un PR, ReviewLens recuerda la pestaña, el bloque o archivo, la posición
del scroll, el panel derecho y la selección donde lo dejaste.

## 4b. Conversaciones existentes

La pestaña **Conversaciones** muestra los hilos de revisión que ya existen en GitHub. Cada hilo
es una tarjeta con el archivo, las líneas y su estado (Abierto o Resuelto); haz clic en el
encabezado para plegarla. El comentario se muestra con formato: el título en negrita y las
secciones **Impacto** y **Sugerencia** separadas. Las respuestas quedan detrás de **Ver N
respuestas**. **Ver código** lleva a esa línea del diff.

Primero aparecen los hilos abiertos, luego los obsoletos (su línea ya no existe) y al final los
resueltos, que se ocultan salvo que pulses **Ver resueltos**. Para responder, pulsa
**Responder**, escribe el texto, pulsa **Enviar** y luego **Confirmar**: antes de enviar se
indica con qué cuenta se publicará.

El panel lateral (Chat, Borradores y Conversaciones) se minimiza con **»** y queda como una
franja con accesos a cada pestaña; **«** lo vuelve a abrir. La app recuerda la elección.

**Resolver** y **Reabrir** también piden confirmación con la cuenta. La app consulta el estado
actual en GitHub antes de cambiarlo: si el hilo ya estaba en ese estado no hace nada, y si tu
cuenta no tiene permiso el botón queda deshabilitado con el motivo. Si GitHub no entrega el
estado de resolución, los hilos se muestran igual con un aviso y sin esos botones.

## 5. Finalizar y publicar

**Finalizar revision** abre el diálogo final:

1. Elige la decisión: Comentar, Aprobar o Solicitar cambios, y escribe el resumen.
   En **Comentarios a publicar** aparecen tus borradores, marcados: desmarca los que no
   quieras enviar. No hace falta aprobarlos antes en la pestaña Borradores.
2. Pulsa **Ver vista previa**: verás la identidad de `gh`, el repositorio, el SHA, el cuerpo
   exacto y cada comentario, con avisos (bloques sin revisar, aprobar tu propio PR...).
3. Confirma para publicar. Cualquier cambio posterior invalida la vista previa.

Antes de publicar, ReviewLens comprueba que el PR siga en el mismo head. Si GitHub no
responde a tiempo, la app consulta las reviews del PR para saber si llegó, en vez de
reintentar a ciegas. El recibo final enlaza a la review en GitHub.

## 6. Cuando llegan commits nuevos

1. Pulsa **Actualizar PR**. Si el PR cambió, se abre el snapshot nuevo en la pestaña
   **Delta**.
2. El Delta compara contra tu último punto de revisión:
   - **Nuevos commits**: solo lo que cambió entre el head revisado y el actual. Si hubo un
     force-push, lo avisa.
   - **La base cambió** (rebase): compara los cambios del PR archivo por archivo y lista los
     archivos que salieron del PR.
   - **Diff completo**: cuando no hay punto de revisión, cambió la rama destino o faltan
     commits locales; siempre con el motivo.
   - Los archivos con el mismo cambio que ya revisaste aparecen aparte.
3. Cuando termines, pulsa **Marcar PR como revisado hasta aqui** para fijar el nuevo punto
   de partida.

El Delta es de solo lectura: los comentarios se anclan al diff completo del PR (pestaña
Archivos), que es el que GitHub valida.

## Buenas prácticas

- Vincula el repositorio local: el agente ve el código completo del head y no solo el diff.
- Trata los hallazgos como hipótesis y verifícalos en el código antes de comentar.
- Usa modelos rápidos (por ejemplo, haiku) para PRs pequeños y modelos más capaces para
  cambios grandes o delicados.
