# Guía del MCP: que tu IA controle el iPhone

El agente incluye un servidor [MCP](https://modelcontextprotocol.io). Tu IA puede ver la pantalla del iPhone, tocar, escribir y abrir apps. No se instala nada en el teléfono.

## Antes de empezar

1. iPhone con iOS 27+ y modo desarrollador activo.
2. Emparejado con este equipo. Si la app iOS Remote Control ya muestra tu pantalla, está listo.
3. [uv](https://docs.astral.sh/uv/) instalado.

Tras reiniciar el iPhone, abre la app una vez: monta la DeveloperDiskImage que el MCP necesita.

## Instalación

No hace falta clonar el repositorio. En Linux y macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/danieldussan/ios-remote-control/main/scripts/install-mcp.sh | bash
```

Instala el comando `ios-agent` con `uv` y lo registra en Claude Code como `iphone`, para todos tus proyectos. Abre una sesión nueva y comprueba con `/mcp`.

| Acción | Comando |
|---|---|
| Actualizar | `uv tool upgrade ios-agent` |
| Desinstalar | `claude mcp remove --scope user iphone && uv tool uninstall ios-agent` |

Desde un clon del repo, `scripts/install-mcp.sh [install|update|uninstall]` hace lo mismo.

### Windows u otro cliente MCP

```bash
uv tool install "ios-agent[ocr] @ git+https://github.com/danieldussan/ios-remote-control#subdirectory=agent"
```

Y registra el comando en tu cliente (Claude Desktop, Cursor…):

```json
{ "mcpServers": { "iphone": { "command": "ios-agent", "args": ["mcp"] } } }
```

Si el cliente no encuentra `ios-agent`, usa la ruta completa: la carpeta que muestra `uv tool dir --bin`. En Claude Code: `claude mcp add --scope user iphone -- ios-agent mcp`.

### Para desarrollar

Para probar cambios locales sin instalar:

```bash
claude mcp add iphone -- uv run --directory "$PWD/agent" python -m ios_agent mcp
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
| `type_text` | Escribe en el campo enfocado, con tildes y emojis |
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
- Pantalla en horizontal sin probar.
- iOS no guarda los huecos entre iconos al escribir la pantalla de inicio. `move_to_folder` los rehace arrastrando, con OCR local (extra `ocr`, sin gastar IA). Omite las páginas con widgets y avisa de lo que no pudo rehacer. Calibrado en un iPhone de 6 filas en vertical.
