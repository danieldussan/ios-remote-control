# Guía del MCP: que tu IA controle el iPhone

El agente incluye un servidor [MCP](https://modelcontextprotocol.io). Tu IA puede ver la pantalla del iPhone, tocar, escribir y abrir apps. No se instala nada en el teléfono.

## Antes de empezar

1. iPhone con iOS 27+ y modo desarrollador activo.
2. Emparejado con este equipo. Si la app iOS Remote Control ya muestra tu pantalla, está listo.

Tras reiniciar el iPhone, abre la app una vez: monta la DeveloperDiskImage que el MCP necesita.

## Instalación

El MCP es el mismo binario que usa la app (`ios-agent mcp`): no hace falta Python ni `uv`. En Linux y macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/danieldussan/ios-remote-control/main/scripts/install-mcp.sh | bash
```

El script usa el agente de la app instalada. Si no hay app, descarga el de la última release a `~/.local/bin/ios-agent` y comprueba su SHA-256. Después lo registra en Claude Code como `iphone`, para todos tus proyectos; sin Claude Code, imprime la configuración para pegar. Abre una sesión nueva y comprueba con `/mcp`.

> Las releases hasta la v0.1.2 no traen el binario suelto: la descarga funciona a partir de la próxima. Mientras tanto, instala la app compilada o usa la opción [Desde el código](#desde-el-código).

| Acción | Comando |
|---|---|
| Actualizar | `scripts/install-mcp.sh update` (con la app, se actualiza al actualizar la app) |
| Desinstalar | `scripts/install-mcp.sh uninstall` |

Sin clonar el repositorio, añade la acción al final del `curl`: `… | bash -s uninstall`.

Si antes instalaste la versión en Python con `uv`, el script se detiene para no pisarla: quítala con `uv tool uninstall ios-agent` y repite.

### Windows

Descarga `ios-agent-x86_64-pc-windows-msvc.exe` y `SHA256SUMS` de [Releases](../../../releases), compara el resultado de `Get-FileHash` con la lista y guárdalo como `ios-agent.exe` en una carpeta fija. Luego regístralo en tu cliente (Claude Desktop, Cursor…) con la ruta completa:

```json
{ "mcpServers": { "iphone": { "command": "C:/Users/TU_USUARIO/.local/bin/ios-agent.exe", "args": ["mcp"] } } }
```

En Claude Code: `claude mcp add --scope user iphone -- C:/Users/TU_USUARIO/.local/bin/ios-agent.exe mcp`. Windows está sin probar.

### Desde el código

```bash
(cd panel && bun install && bun run build)
(cd rust && cargo build --release --bin ios-agent)
claude mcp add iphone -- "$PWD/rust/target/release/ios-agent" mcp
```

## Uso

Pídelo con tus palabras:

- "Mira la pantalla de mi iPhone y dime qué notificaciones hay."
- "Abre la calculadora y multiplica 48 por 17."
- "Busca 'recibo de luz' en Mail y resúmeme el último."
- "Abre Notas y escribe la lista de compras, pero no la compartas."

Funciona mejor si dices la app, el objetivo y dónde detenerse ("no envíes nada").

| Herramienta | Qué hace |
|---|---|
| `screenshot` | Captura la pantalla |
| `tap` | Toca un punto de la última captura |
| `swipe` | Desliza (desplazar, cambiar de página); con `hold` y `hold_end` arrastra iconos |
| `type_text` | Escribe en el campo enfocado, con tildes y emojis (pega una sola vez desde el portapapeles) |
| `press_key` | `enter`, `backspace`, `tab`, `escape` y flechas |
| `press_button` | `home`, `lock`, `volume-up`, `volume-down` |
| `list_apps` | Apps instaladas y su `bundle_id` |
| `launch_app` | Abre una app sin cerrar su estado |
| `home_layout` | Lee las páginas y carpetas de la pantalla de inicio |
| `move_to_folder` | Mete varias apps en una carpeta (la crea si no existe) sin arrastrar; guarda copia en `~/.config/ios-remote-control/` |

## Ver lo que hace la IA

Deja la app iOS Remote Control abierta. El MCP envía toques y teclado por la sesión de su visor y ves cada paso en vivo; puedes tocar tú también, pero no a la vez que la IA.

Con la app cerrada el MCP abre su propia sesión y funciona igual, solo que sin vista.

## Conexión

El MCP usa la que tengas elegida en la app: **Automático**, **USB** o **Red / Tailscale** (en Automático cambia solo al conectar o quitar el cable). Si la cambias, reinicia el servidor MCP (en Claude Code, desde `/mcp`).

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
| Los toques no hacen nada | El iPhone debe estar desbloqueado y con la pantalla encendida. Pon el Bloqueo automático en "Nunca". |
| El visor se corta cuando actúa la IA | La app debe usar el puerto 8765. Con otro, define `IOSRC_AGENT_URL`. |
| No se conecta por red | Tailscale activo en el iPhone y pantalla encendida. |

## Límites

- Probado solo en Linux; Windows y macOS sin probar.
- La IA se guía por capturas: cada paso tarda unos segundos y puede fallar un toque.
- No puede desbloquear el iPhone ni usar Face ID.
- No gira la pantalla; en horizontal está sin probar.
- iOS no guarda los huecos entre iconos al escribir la pantalla de inicio. `move_to_folder` puede rehacerlos arrastrando, comparando capturas (sin OCR y sin gastar IA), pero viene **desactivado**: se activa con la variable `IOSRC_RESTORE_GAPS=1` en el servidor MCP. La detección solo se ha probado en un iPhone, por USB, y omite las páginas con widgets. La respuesta avisa de lo que no pudo rehacer.
