# Guía del MCP: que tu IA controle el iPhone

El agente incluye un servidor [MCP](https://modelcontextprotocol.io). Tu IA puede ver la pantalla del iPhone, tocar, escribir y abrir apps. No se instala nada en el teléfono.

## Antes de empezar

1. iPhone con iOS 27+ y modo desarrollador activo.
2. Emparejado con este equipo. Si la app Ares Connect ya muestra tu pantalla, está listo.
3. Suscripción activa de Ares y sesión iniciada (ver [Iniciar sesión](#iniciar-sesión)).

Tras reiniciar el iPhone, abre la app una vez: monta la DeveloperDiskImage que el MCP necesita.

## Instalación

El MCP es el mismo binario que usa la app (`ares-connect-agent mcp`). En Linux y macOS:

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-mcp.sh | bash
```

El script usa el agente de la app instalada. Si no hay app, descarga el de la última release a `~/.local/bin/ares-connect-agent` y comprueba su SHA-256 (hay binarios para Linux x86_64, Windows x86_64 y macOS con Apple Silicon). Después lo registra en Claude Code como `iphone`, para todos tus proyectos; sin Claude Code, imprime la configuración para pegar. Abre una sesión nueva y comprueba con `/mcp`.

| Acción | Comando |
|---|---|
| Actualizar | el mismo `curl`, terminado en `\| bash -s update` (con la app, se actualiza al actualizar la app) |
| Desinstalar | el mismo `curl`, terminado en `\| bash -s uninstall` |

Si usas el MCP descargado aparte de la app, actualízalo junto con ella: un MCP 1.x no se turna contigo.

### Iniciar sesión

Si ya iniciaste sesión en la app, el MCP usa esa misma sesión. Si no, el script te muestra el comando: `ares-connect-agent login` (con la ruta completa). Abre el navegador para entrar con tu cuenta de Ares. `ares-connect-agent account` muestra el estado. Sin conexión con el servicio, funciona hasta 72 horas.

### Windows

Descarga `ares-connect-agent-x86_64-pc-windows-msvc.exe` y `SHA256SUMS` de la [página de descargas](https://github.com/danieldussan/ares-connect-releases/releases/latest), compara el resultado de `Get-FileHash` con la lista y guárdalo como `ares-connect-agent.exe` en una carpeta fija. Inicia sesión con `ares-connect-agent.exe login` y regístralo en tu cliente (Claude Desktop, Cursor…) con la ruta completa:

```json
{ "mcpServers": { "iphone": { "command": "C:/Users/TU_USUARIO/.local/bin/ares-connect-agent.exe", "args": ["mcp"] } } }
```

En Claude Code: `claude mcp add --scope user iphone -- C:/Users/TU_USUARIO/.local/bin/ares-connect-agent.exe mcp`. Windows está sin probar.

### Con otros asistentes

En la app, el botón **Conectar tu IA** muestra estas instrucciones con la ruta de tu instalación. `AGENTE` es la ruta completa de `ares-connect-agent` (en Linux, `~/.local/lib/ares-connect/ares-connect-agent`).

| | Comando |
|---|---|
| Claude Code | `claude mcp add --scope user iphone -- AGENTE mcp` |
| Codex | `codex mcp add iphone -- AGENTE mcp` |
| Gemini CLI | `gemini mcp add -s user iphone AGENTE mcp` |
| VS Code | `code --add-mcp '{"name":"iphone","type":"stdio","command":"AGENTE","args":["mcp"]}'` |

Claude Desktop (`claude_desktop_config.json`), Cursor (`~/.cursor/mcp.json`) y otros clientes:

```json
{ "mcpServers": { "iphone": { "command": "AGENTE", "args": ["mcp"] } } }
```

Reinicia el asistente después de registrarlo.

## Uso

Pídelo con tus palabras:

- "Mira la pantalla de mi iPhone y dime qué notificaciones hay."
- "Abre la calculadora y multiplica 48 por 17."
- "Busca 'recibo de luz' en Mail y resúmeme el último."
- "Abre Notas y escribe la lista de compras, pero no la compartas."

Funciona mejor si dices la app, el objetivo y dónde detenerse ("no envíes nada").

| Herramienta | Qué hace |
|---|---|
| `list_devices` | Tus iPhone y iPad: `id`, nombre, `kind` (`iPhone`, `iPad` o `null`), si está conectado, si lo está usando la IA o una persona y `locked`: `true`, `false` o `null` si no se sabe |
| `screenshot` | Captura la pantalla |
| `tap` | Toca un punto de la última captura |
| `swipe` | Desliza (desplazar, cambiar de página); con `hold` y `hold_end` arrastra iconos |
| `type_text` | Escribe en el campo enfocado, con tildes y emojis (pega una sola vez desde el portapapeles) |
| `press_key` | `enter`, `backspace`, `tab`, `escape` y flechas |
| `press_button` | `home`, `lock`, `volume-up`, `volume-down` |
| `list_apps` | Apps instaladas y su `bundle_id` |
| `launch_app` | Abre una app sin cerrar su estado |
| `home_layout` | Lee las páginas y carpetas de la pantalla de inicio |
| `move_to_folder` | Mete varias apps en una carpeta (la crea si no existe) sin arrastrar; guarda copia en `~/.config/ares-connect/`, con el `id` del iPhone en el nombre (`home-layout-backup-<id>.plist`) |
| `list_secrets` | Nombres de tus secretos guardados (nunca los valores) |
| `type_secret` | Pide escribir un secreto por su nombre en el campo seleccionado del iPhone |
| `complete_passcode` | Escribe el PIN guardado en una [confirmación con el código dentro de una app](#confirmar-con-el-pin-dentro-de-las-apps), sin mostrárselo a la IA |

### Varios iPhone

Puedes añadir hasta 10 en la app, con **Agregar iPhone**. Todas las herramientas, menos `list_secrets` y `list_devices`, aceptan `device`: el `id` del iPhone o su nombre (sin distinguir mayúsculas), si solo uno se llama así.

- Con un solo iPhone registrado, `device` se puede omitir.
- Con varios, omitirlo es un error que los lista y no se toca ninguno.
- Las coordenadas valen para la última captura **de ese iPhone**.

Basta con decir cuál: "abre la calculadora en el iPhone de Ana".

## Secretos

Un secreto es un código o una clave que tu IA puede pedir que se escriba en el iPhone sin recibir su valor desde Ares Connect.

**Guardarlo.** En la app, **Secretos → Nuevo secreto**: escribe un nombre (mayúsculas, números y guion bajo, por ejemplo `PIN_CODE`) y el valor (de 1 a 1024 bytes). Se guarda en el almacén de contraseñas del sistema y no se vuelve a mostrar; solo se puede reemplazar o eliminar. En Linux necesitas GNOME Keyring o KWallet desbloqueado. Se hace en el propio computador, no por acceso remoto.

**Usarlo.** La app debe estar abierta y mostrando el iPhone. Pide, por ejemplo, "escribe `PIN_CODE` en ese campo". La app te muestra el nombre del secreto y el iPhone donde se escribirá, y tú pulsas **Permitir** o **Denegar**; sin respuesta en 55 segundos no se escribe nada. La aprobación vale para ese secreto en ese iPhone: se pide la primera vez de cada combinación en la sesión. Solo se puede aprobar en la ventana de la app: ni desde un navegador ni por el MCP. Si el MCP usa su propia sesión (app cerrada), no puede escribir secretos.

Un valor de 1 a 64 dígitos se teclea tecla por tecla (sirve en el teclado de la pantalla de bloqueo). Cualquier otro se pega y después se vacía el portapapeles del iPhone.

**Escribir sin preguntar.** Está desactivado de fábrica y solo tú puedes activarlo, en la app. Mientras esté activo, tu IA y cualquier programa de este equipo que use Ares Connect puede escribir cualquier secreto guardado, en cualquiera de tus iPhone, sin preguntarte. **Sigue activo hasta que lo desactives**, aunque cierres la app o la sesión. La app muestra un aviso mientras tanto.

### Qué no protege esto

La aprobación detiene a un agente que usa las herramientas que le diste, incluso si un texto en pantalla lo engaña. No detiene un programa hecho para atacar que se ejecute con tu usuario en este equipo. Ese programa puede:

1. **Leer el almacén de contraseñas directamente.** En Linux, cualquier programa de tu usuario puede pedirle los datos a un llavero desbloqueado; el Administrador de credenciales de Windows funciona igual. macOS te pregunta antes.
2. **Arrancar su propio agente** y darle órdenes como lo hace la app.
3. **Hacer clic por ti** con entradas simuladas (X11, Windows, o macOS con permiso de Accesibilidad).
4. **Reemplazar o depurar la app**, abrir la depuración del WebView, ocupar el puerto 8765 antes de que la app arranque o leer su memoria donde el sistema lo permita. En Windows también puede duplicar el canal por el que la app habla con el agente.
5. **Leer el valor en el iPhone.** Una vez aprobado, el agente elige dónde se escribe: en un campo visible, una captura lo muestra. Durante menos de un segundo, un texto pegado también está en el portapapeles del iPhone, donde podría tomarlo un programa con su propia conexión al iPhone o el portapapeles compartido de Apple.
6. **Reemplazar o eliminar** un secreto con la clave de acceso. Así no obtiene el valor, y la aprobación se anula.
7. **Aprovechar un almacén sin cifrar**: un llavero de GNOME con contraseña vacía guarda el texto plano en disco. La app no puede detectarlo.
8. Si el proceso se cierra a la fuerza en mitad de un pegado, nadie vacía el portapapeles.

Además, con **Escribir sin preguntar** activo, cualquier programa que tenga la clave de acceso puede escribir cualquier secreto, y como la opción se recuerda en el almacén del sistema, un programa de tu usuario podría activarla escribiendo allí. Una barrera real contra los puntos 1 y 2 requiere una contraseña maestra, un usuario de sistema aparte o una confirmación por hardware. Guarda solo lo que aceptes en estas condiciones.

En macOS, el sistema vuelve a pedir acceso al llavero después de cada actualización. Los secretos no se han probado en Windows ni en macOS.

## Desbloqueo automático

Se activa por iPhone en la app (**Ajustes → Este iPhone** o **Secretos**) guardando su PIN de 4 o 6 dígitos. La IA nunca lo recibe. Cuando una acción encuentra el iPhone bloqueado, primero se desbloquea:

- Con `tap`, `swipe`, `type_text`, `type_secret` y `press_key` **no se hace la acción**, porque las coordenadas y el campo eran los de la pantalla bloqueada. La IA recibe: "el iPhone estaba bloqueado y ya se desbloqueó; no se hizo la acción: toma otra captura".
- `launch_app`, `press_button home` y `move_to_folder` continúan.
- `lock` y los botones de volumen nunca desbloquean.

El PIN se escribe una sola vez por bloqueo. Si no abre, hay que desbloquear a mano o cambiar el PIN. Tras reiniciar el iPhone, el primer desbloqueo es a mano. No se ha probado en iPhone con botón de inicio.

En iPad solo se ofrece en los que tienen botón de inicio y Touch ID: en vez de deslizar, toca "Usar código". La secuencia completa todavía no se ha probado en un iPad real.

## Confirmar con el PIN dentro de las apps

Algunas acciones, como vincular un dispositivo en WhatsApp, piden Face ID o el código del iPhone. Con `complete_passcode` la IA pide que se escriba el PIN guardado, sin verlo. Viene desactivado: se activa por iPhone en **Ajustes → Este iPhone**, solo en el computador donde está la app, y requiere el desbloqueo automático. Solo en iPhone con Face ID.

- Antes, el PIN guardado debe haber abierto ese iPhone al menos una vez con el desbloqueo automático. Después de guardar un PIN, bloquea el iPhone y deja que la app lo desbloquee.
- Se escribe una sola vez por petición. La app no puede saber si la confirmación lo aceptó: la IA lo comprueba con una captura.
- Van solas hasta 3 confirmaciones cada 5 minutos, y hasta 5 entre un desbloqueo automático y el siguiente. A partir de ahí la app pregunta cada vez y espera 30 segundos; sin respuesta, no se escribe nada. «Pedir aprobación» desactivado (para los secretos) no afecta a esta pregunta. El tope existe porque, si cambiaste el PIN en iOS, cada intento es un código errado.
- El intento se anota antes de escribir y cuenta aunque no llegue la respuesta; si no se puede anotar, no se escribe nada. Que lo abra Face ID, o abrirlo a mano, no reinicia la cuenta de 5; bloquear y desbloquear no vacía la ventana de 5 minutos. Si no se permite, no se vuelve a preguntar durante un minuto, y mientras se decide la IA no puede tocar ese iPhone.
- Si el PIN salió y no llegó respuesta (`prompt_unsure`), puede haberse escrito o no: no se repite, se comprueba con una captura.
- Un PIN que ya salió y está en cola detrás de otra orden lenta se escribe aunque una persona tome el control después.
- Cada petición queda en el registro de actividad, también las rechazadas.

**Qué no protege:**

- **No se comprueba que el diálogo sea de iOS.** Una app que lo imite recibiría el PIN.
- El PIN se escribe en lo que tenga el foco. Si la IA lo pide sin ningún diálogo y con un campo de texto seleccionado, el PIN queda escrito ahí y la IA podría verlo en una captura.
- La IA puede aprobar cualquier cosa que una app pida de verdad.
- Si cambias el código del iPhone sin guardar el nuevo, cada petición escribe el anterior y cuenta como un intento fallido en iOS: hasta 3 antes de que se detenga.

Probado una vez en un iPhone real con Face ID, por USB, al vincular un dispositivo en WhatsApp. Por red y el límite de 3 no se han probado en un iPhone.

La última imagen de cada iPhone y el registro de actividad quedan en memoria; el registro solo se guarda en disco si activas **Ajustes → Aplicación → Guardar el registro en este equipo**.

## Ver lo que hace la IA

Deja la app Ares Connect abierta. El MCP envía toques y teclado por la sesión de su visor y ves cada paso en vivo en el visor de ese iPhone.

Tú y la IA se turnan en cada iPhone. Mientras la IA lo usa (y hasta 30 segundos después de su última acción), tus toques y teclas no llegan y el visor muestra **La IA está usando este iPhone**. Pulsa **Tomar el control** para recuperarlo: la IA deja de actuar en ese iPhone mientras lo sigas usando y hasta un minuto después. Si eres tú quien lo está usando, la IA espera unos segundos y, si no lo sueltas, falla.

Con la app cerrada el MCP abre su propia sesión y funciona igual, solo que sin vista.

## Conexión

Cada iPhone tiene la suya. El MCP usa la que tengas elegida para él en la app: **Automático**, **USB** o **Red / Tailscale** (en Automático cambia solo al conectar o quitar el cable). Si la cambias, reinicia el servidor MCP (en Claude Code, desde `/mcp`).

Con la app abierta, las capturas pasan por ella. En una red muy lenta una puede tardar hasta dos minutos y medio, y si no llega falla con un mensaje claro.

## Seguridad

- La IA ve todo lo que hay en pantalla: mensajes, códigos de verificación, datos bancarios. Eso se envía al proveedor del modelo.
- Un texto en pantalla (un mensaje, una web) puede intentar darle órdenes. No apruebes automáticamente `tap`, `type_text` ni `launch_app` si hay chats o bancos abiertos.
- El servidor le indica que pida confirmación antes de enviar, pagar o borrar, pero es una instrucción, no un bloqueo.
- `type_text` sobrescribe el portapapeles del iPhone.

## Problemas frecuentes

| Síntoma | Qué hacer |
|---|---|
| Error al capturar tras reiniciar el iPhone | Abre la app una vez para montar la DeveloperDiskImage. |
| "toma una screenshot antes" | Las coordenadas se miden sobre una captura; la IA debe pedirla primero. |
| Los toques no hacen nada | El iPhone debe estar desbloqueado y con la pantalla encendida. Pon el Bloqueo automático en "Nunca" o activa el [desbloqueo automático](#desbloqueo-automático). |
| El visor se corta cuando actúa la IA | La app debe usar el puerto 8765. Con otro, define `IOSRC_AGENT_URL`. |
| No se conecta por red | Tailscale activo en el iPhone y pantalla encendida. |

## Límites

- Una persona lo ha probado solo en Linux; Windows y macOS sin probar.
- La IA se guía por capturas: cada paso tarda unos segundos y puede fallar un toque.
- No usa Face ID. Para que se desbloquee solo, activa el [desbloqueo automático](#desbloqueo-automático) con su PIN.
- No gira la pantalla; en horizontal está sin probar.
- iOS no guarda los huecos entre iconos al escribir la pantalla de inicio. `move_to_folder` puede rehacerlos arrastrando, comparando capturas (sin OCR y sin gastar IA), pero viene **desactivado**: se activa con la variable `IOSRC_RESTORE_GAPS=1` en el servidor MCP. La detección solo se ha probado en un iPhone, por USB, y omite las páginas con widgets. La respuesta avisa de lo que no pudo rehacer.
