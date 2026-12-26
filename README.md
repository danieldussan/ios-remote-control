<p align="center"><img src="assets/icon.svg" alt="Ares Connect" width="96"></p>

<h1 align="center">Ares Connect</h1>

<p align="center">Ve y controla tu iPhone desde tu computador, sin instalar nada en el teléfono.</p>

<p align="center"><a href="README.en.md">English</a> · Español</p>

<p align="center"><img src="docs/screenshot.png" alt="Ares Connect mostrando la pantalla de un iPhone" width="720"></p>

## Qué es

Una app de escritorio que muestra la pantalla de un iPhone en directo y permite tocarla, deslizar, escribir y usar los botones físicos. Puedes registrar hasta 10 iPhone y cambiar de uno a otro; solo se transmite el video del que estás viendo. Incluye un servidor [MCP](docs/mcp.md) para que tu IA lo controle mientras la miras, y acceso remoto desde otro dispositivo de tu red privada. Con la app abierta, las capturas del MCP son ligeras y funcionan en redes lentas; sin ella, o con `--full-screenshots`, son las originales del iPhone, de varios MB. **Calidad del video** se ajusta sola en redes lentas (**Automática**); elegir Normal o Ligera para un iPhone lo desactiva.

**Necesita una suscripción activa de Ares** ([aresbot.app](https://aresbot.app)).

Probado por una persona: **solo Linux**. Las versiones de Windows y macOS se compilan pero nadie las ha probado.

## Requisitos

| | |
|---|---|
| Cuenta | Suscripción activa de Ares. |
| iPhone | **iOS 27 o superior** con el modo desarrollador activo (la app te ayuda a activarlo). |
| Linux | x86_64, `webkit2gtk-4.1` y `gtk3`. Para USB: `usbmuxd`. |
| Windows | x86_64. Para USB: iTunes o "Apple Devices". |
| Acceso remoto | [Tailscale](https://tailscale.com) en ambos dispositivos, con HTTPS habilitado en tu tailnet. |

## Instalación

**Linux** (recomendada; usa el WebKitGTK de tu sistema, sin root, en `~/.local`):

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-linux.sh | bash
```

También hay `.deb` y `.AppImage` en la [página de descargas](https://github.com/danieldussan/ares-connect-releases/releases/latest). El `.AppImage` trae su propio WebKit y puede fallar en distros rodantes con Wayland.

**Windows:** descarga `ares-connect-windows-x86_64.exe` de la [página de descargas](https://github.com/danieldussan/ares-connect-releases/releases/latest). No está firmado: SmartScreen mostrará un aviso.

Cada release incluye `SHA256SUMS` para comprobar las descargas.

## Actualización

La app avisa cuando hay una versión nueva.

| Instalación | Cómo actualizar |
|---|---|
| Windows y AppImage | Botón **Actualizar** del aviso: descarga, instala y reinicia. |
| `install-linux.sh` | `curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-linux.sh \| bash -s update` |
| `.deb` | Descarga el nuevo e instálalo. |

Para desinstalar la instalación de `install-linux.sh`, usa el mismo comando con `uninstall`.

## Iniciar sesión

Abre la app y pulsa **Iniciar sesión**: se abre el navegador, entras con tu cuenta de Ares y vuelves a la app. Se hace desde el propio computador, no por acceso remoto. Sin interfaz: `ares-connect-agent login` (`account` muestra el estado y `logout` cierra la sesión).

### Sin conexión

Si el computador se queda sin conexión con el servicio, Ares Connect sigue funcionando hasta **72 horas** desde la última comprobación. Después necesita conectarse de nuevo.

## Primer uso

1. Conecta el iPhone por USB, desbloquéalo y toca **Confiar**.
2. Si el modo desarrollador está apagado, pulsa **Activar** y sigue los pasos.
3. Toca, desliza y escribe en el visor. Pon el **Bloqueo automático** del iPhone en "Nunca" mientras lo controlas; con el desbloqueo automático es opcional.

Sin cable: en **Ajustes → Este iPhone** elige *Red*, pulsa **Emparejar por USB** (una vez), elige tu iPhone y guarda.

**Varios iPhone:** pulsa **Agregar iPhone** y sigue los pasos: cable, confianza, modo desarrollador, emparejar (opcional) y nombre. Cada iPhone tiene su propia conexión. **Flota** los muestra todos.

**Estadísticas:** latencia, cortes y datos que envía cada iPhone, con un diagnóstico para copiar.

## Desbloqueo automático

Con el PIN de un iPhone guardado, la app lo desbloquea cuando haga falta. Viene desactivado y se activa por iPhone en **Ajustes → Este iPhone** (o en **Secretos**), solo en el computador donde está la app. **Quien controle tu IA podrá entrar al iPhone.** El PIN se guarda en el almacén de contraseñas del sistema y se borra al desactivarlo o al quitar el iPhone.

- Solo códigos de 4 o 6 dígitos.
- Un solo intento por cada bloqueo: si falla, desbloquéalo a mano o cambia el PIN.
- Tras reiniciar el iPhone, el primer desbloqueo es a mano.
- Opcional y desactivado: que la IA [confirme con el PIN dentro de las apps](docs/mcp.md#confirmar-con-el-pin-dentro-de-las-apps). No se comprueba que el diálogo sea de iOS: una app que lo imite recibiría el PIN. Si no hay diálogo pero sí un campo de texto activo, el PIN se escribe ahí y la IA puede verlo en una captura. Máximo 3 confirmaciones por cada desbloqueo automático.
- No está disponible en iPhone con botón de inicio (SE, 8 y anteriores).

## Qué se guarda

La última imagen de cada iPhone y el registro de actividad (qué pasó, nunca lo que se escribió) quedan en memoria y se pierden al cerrar la app. Para conservar el registro en el computador, activa **Ajustes → Aplicación → Guardar el registro en este equipo**.

## Secretos

En **Secretos** puedes guardar códigos o claves que tu IA puede pedir que se escriban en el iPhone sin recibir su valor; tú lo apruebas en la app. No protege contra un programa malicioso que se ejecute con tu usuario: lee [cómo funciona y sus límites](docs/mcp.md#secretos).

## Acceso remoto

En **Ajustes → Acceso remoto** activa **Entrar desde tu teléfono**. En el otro dispositivo, con Tailscale y la misma cuenta, abre la dirección que muestra la app y escanea el QR o pega la clave de acceso. Usa `tailscale serve` (solo tu tailnet, nunca Funnel).

## Problemas frecuentes

| Síntoma | Qué hacer |
|---|---|
| "Falta el servicio USB de Apple" | Instala `usbmuxd` (Linux) o iTunes / "Apple Devices" (Windows). |
| `does not offer ... displayservice` | Pulsa **Reiniciar la conexión** en el visor. |
| El vídeo se corta cada pocos segundos | La pantalla del iPhone se apaga: Bloqueo automático en "Nunca". |
| El vídeo va a saltos | En **Calidad del video**, elige **Ligera**. |
| No se alcanza el iPhone (modo red) | Tailscale activo en el iPhone y pantalla encendida. |
| La red va lenta o inestable | Mira **Estadísticas** y, en **Calidad del video**, elige **Ligera**. |
| `access denied` al activar el acceso remoto | Ejecuta una vez `sudo tailscale set --operator=$USER`. |
| Un puerto ya está en uso | Cambia `viewer_port` en `~/.config/ares-connect/agent.json`. |

## Créditos

[idevice](https://github.com/jkcoxson/idevice) · [pymobiledevice3](https://github.com/doronz88/pymobiledevice3) y [DeveloperDiskImage](https://github.com/doronz88/DeveloperDiskImage) · [Tauri](https://tauri.app) · [SvelteKit](https://svelte.dev) · [axum](https://github.com/tokio-rs/axum) · [SDK de MCP para Rust](https://github.com/modelcontextprotocol/rust-sdk). Las licencias de terceros van en `THIRD-PARTY-NOTICES.txt` de cada release.

## Licencia

Software propietario. Todos los derechos reservados: ver [LICENSE](LICENSE).
