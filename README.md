# Devxpert

Prototipo de una aplicación desktop en Rust para coordinar un equipo de agentes de desarrollo.

**Devxpert** es el punto central donde el Team Lead conecta especialistas, delega trabajo, supervisa outputs y mantiene el backlog de ingeniería.

## Qué incluye

- Interfaz tipo chat entre el usuario y el Team Lead.
- Team Lead como coordinador central.
- Agentes de Backend, Infrastructure y QA/Security.
- Backlog tipo Kanban con `Backlog`, `In progress`, `Blocked` y `Done`.
- Panel de detalles con el último output de cada tarea.
- Actividad reciente del equipo.
- Simulación de delegación y desbloqueo de tareas.
- Creación de nuevas tareas desde el chat.

## Ejecutar

Instala Rust desde [rustup.rs](https://rustup.rs/) y luego ejecuta:

```bash
cargo run
```

## Sesiones y menciones

En macOS, abre Devxpert desde una terminal donde estén disponibles `tmux` y `codex`. Comprueba la sesión con `codex login status`. Si se detecta la CLI, el selector **Codex CLI** se activa al inicio. Desmárcalo para usar datos simulados. Sin tmux, Devxpert puede invocar Codex desde un hilo local.

- Sin mención responde el Team Lead. Un plan para otro agente puede asignarse al backlog sin hacer otra llamada de pago.
- `@backend diseña la API` envía el mensaje al especialista. `@infra @qa revisen Docker` hace una invocación por agente mencionado.
- `@backend estado #105`, `elimina #107` y `restaura #107` se envían a Codex. El borrado archiva la tarea y reserva su número. Una orden ambigua requiere aclaración.
- Las consultas y la planificación usan `codex exec` en modo efímero y de solo lectura. Se envían el mensaje, las instrucciones del rol y hasta dos mensajes anteriores de 450 caracteres cada uno. Codex puede leer el proyecto. No incluyas secretos. No se agregan claves a la aplicación.
- Cada envío empieza con GPT-6 Luna y esfuerzo bajo. Los términos de mayor complejidad activan una sugerencia de GPT-6.2 Sol según el rol. Elegir Sol solo afecta a ese agente en el siguiente envío. El número mostrado es el de invocaciones CLI previstas. No representa tokens, créditos ni un límite garantizado de uso. Consulta la [guía oficial de consumo](https://developers.openai.com/codex/pricing/).
- No se reintenta automáticamente una llamada fallida. Comprueba la sesión y el modelo si la CLI devuelve un error.

El adaptador Unix de `src/sessions.rs` inicia bajo demanda un servidor tmux aislado con etiqueta `devxpert-<PID>` y sesiones por rol. Los agentes esperan en un socket privado y, tras 60 segundos sin solicitudes, pasan a espera bloqueante sin temporizador. Esta pausa cooperativa mantiene la memoria del proceso. Al cerrar la aplicación se cierran los canales y los workers terminan. Las sesiones no se recuperan entre reinicios.

## Datos y pruebas

El backlog se guarda en texto local en `devxpert-backlog.tsv` en el directorio de ejecución al crear o modificar tareas. El chat y la actividad duran una sesión. Evita incluir secretos en las solicitudes. Usa una sola instancia por archivo. El progreso simulado cambia con el estado y el botón de demo avanza la tarea seleccionada.

Ejecuta `cargo test` para las pruebas de dominio, interfaz y procesos. La prueba de procesos usa sockets heredados y no requiere tmux. Para inspeccionar las sesiones con la app abierta usa `tmux -L devxpert-<PID> list-sessions` sustituyendo el PID por el del proceso principal.

[Diagramas de arquitectura](docs/arquitectura.html) · [Convención Mermaid](skills/devxpert-mermaid/SKILL.md)

## Observar un agente

Abre **Sessions** o pulsa **View** junto a un agente. Si todavía no tiene sesión, usa **Message agent** y envía una solicitud. El monitor consulta el panel cada segundo solo mientras está visible. Muestra hasta 200 líneas de historial además de la pantalla, sin enviar teclas al agente ni reiniciar su temporizador.

**Open in Terminal** conecta un cliente tmux de solo lectura en macOS. Para desconectarte pulsa Ctrl+B y luego D. **Copy attach command** copia el comando de la sesión actual. Si solo está disponible la simulación local, verás las tareas y la actividad sin terminal.

Los paneles muestran la actividad de Codex y su salida final. En simulación muestran hasta 160 caracteres de cada solicitud, las delegaciones, las propuestas simuladas y los cambios de pausa. No envíes secretos por el chat. Los mensajes de sesión no se guardan en devxpert.log.

## Consultar una tarea desde el chat

Prueba `@backend cómo vas con el proyecto`, `@infra estado de la tarea #102` o `#101`. El chat consulta el backlog por agente, número, título o descripción. Si hay varias coincidencias, responde con el número que te interesa. La consulta no modifica el backlog. El agente muestra el porcentaje registrado, el motivo de bloqueo y la última propuesta o informe registrado. No verifica actividad externa.

Solo la simulación usa reglas locales de intención. Con Codex, la IA interpreta el mensaje completo y propone una acción o responde. Devxpert valida el tipo de acción, el destino y los permisos. Para modificar el tablero consulta un solo agente por envío.

## Informes para quien dirige al equipo

En simulación el Team Lead consulta el tablero en memoria. Los listados, conteos y filtros habituales no llaman a Codex. Por ejemplo, prueba «qué tareas hay en el backlog», «qué tareas tiene backend», «cómo va el equipo», «tareas bloqueadas», «tareas archivadas» o «actividad reciente». El listado general incluye todas las columnas y separa el archivo. Para ver solo pendientes, pregunta por la columna Backlog. Los informes no cambian las tareas ni generan eventos de trabajo.

En modo Codex, el Team Lead recibe además un resumen actualizado del tablero, el equipo y los eventos recientes. Para las tareas activas se incluyen extractos de las descripciones e informes. El historial es breve y los informes largos se recortan para limitar consumo. La actividad corresponde a la sesión abierta. Devxpert no conoce cambios externos que no estén registrados en el proyecto.

## Épicas y subtareas

El selector **Destino** del chat indica dónde quedará el trabajo nuevo. Sin épica activa, una solicitud de trabajo inicia una épica. Si la solicitud genera varias asignaciones, se agrupan bajo una sola épica. Los trabajos posteriores se guardan como subtareas hasta cambiar el destino. Las consultas no cambian ese destino.

- `Nueva épica: crea el servicio de pagos` abre otro grupo de trabajo.
- `Usar épica #105` fija el destino. También puedes elegirlo en el chat o pulsar **Continuar en épica** en los detalles.
- `Subtarea de #105: @qa agrega pruebas` apunta a una épica concreta.
- `Subtareas de la épica #105` y `épicas` muestran los grupos locales.

El Kanban cuenta tarjetas principales y permite seleccionar subtareas dentro de ellas. Las épicas con subtareas usan la media de los avances de sus subtareas activas. Un bloqueo de una subtarea bloquea el grupo hasta resolverlo. Al retirar la última subtarea, la épica vuelve a pendiente. **Mover a otra épica** permite reorganizar tareas sin descendientes. El formato TSV v3 conserva los IDs, los vínculos y el destino elegido. Se pueden leer archivos v1 y v2.

## Ejecución de tareas con Codex

En modo Codex CLI, escribe `ejecuta la tarea 110` o pulsa **Ejecutar #110 con Codex** en los detalles. El Team Lead actualiza esa misma tarea y el progreso de su épica. Las subtareas de la épica #105 comparten `work/epic-105/` dentro del directorio desde el que iniciaste Devxpert.

El especialista recibe permiso de escritura en el espacio de trabajo de la épica, con acceso de red desactivado. Backend puede implementar código, Infra preparar configuración y QA crear pruebas en sus propias tareas. No se autorizan despliegues. Las dependencias ausentes pueden impedir la ejecución de pruebas.

Desde el chat se consume una llamada para interpretar el mensaje. El botón de ejecución directa ahorra esa llamada. Una ejecución de Backend o Infra con cambios detectados solicita una segunda llamada de revisión a QA en solo lectura. Si falla la ejecución, faltan cambios o QA no aprueba, la tarea queda bloqueada. Revisa el informe antes de desbloquearla. Los cambios parciales se conservan.
