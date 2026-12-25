# Spec: Ares Connect 2.0, new UI and automatic unlock

## Intent (verbatim, from the owner)
"Como seria la UI, quiero un mockup completo de como seria la nueva UI completamente renovada y con buena UX/UI"

"Pero para que corregir esa pantalla, no vamos a rediseñar todo con el mockup que yo aprobe? seria mejor crearlo ya para no estar creando cosas que van a cambiar despues"

"Vamos con el rediseño completo y lo del PIN, el asistente puede decir la pantalla proximamente y el automatizar, de resto va en al 2.0"

About the PIN (earlier): "lo importante para cuando se bloquean es tener el PIN del telefono para poder desbloquearlo y hacer lo que pida el usuario sin que el usuario tenga que manipular manualmente"

About keyboards (earlier): "el Iphone A esta en ingles [...] el otro que esta en Español el B, en mi teclado fisico lo hace como español latino, y se cambia cuando cuando el idioma del telefono [...] es una pista, pero alguien que lo modifique a mano pueder ser diferente, hay que tenerlo en cuenta"

## Target
`mockups/01-ares-connect.html`, approved. Its data, the "Futuro" notes and the "demo" switcher are not product UI.

## Acceptance criteria
### Screens
1. Sidebar (bottom bar on a phone) with Flota, Control, Secretos, Automatizar, Asistente and Ajustes, and the list of iPhones. It works at 1200, 1000 and 390 px, light and dark, in es, en and pt.
2. **Flota**: one tile per iPhone with its last picture, name, link and state (connected, AI using it, locked, no connection), and its actions: Captura, Bloquear, Desbloquear or Reintentar. Empty state with "Agregar iPhone".
3. **Control**: live picture, iPhone buttons, tabs Acciones / Texto / Actividad, and iOS version, link, battery and fps. States: locked, paused, reconnecting, no connection, AI using it with "Tomar control".
4. **Secretos**: list, create, replace, delete, "pedir aprobación", and the unlock PIN of each iPhone.
5. **Ajustes**: this iPhone (name, connection, automatic unlock, remove), connect your AI, remote access with QR, app version and updates, account.
6. **Agregar iPhone**: guided steps (cable, trust, Developer Mode, optional pairing, name). It resumes at the right step.
7. "Buscar" finds iPhones and sections; keys 1 to 9 choose an iPhone.
8. Automatizar and Asistente only say "Próximamente".

### Nothing is lost
9. Everything 1.x and the multi-device work do still works: account and grace notice, remote access from a phone, connecting an AI, secrets and their approval in the app window, updates, add/pair/rename/remove, zoom, full screen, light mode, clipboard both ways, keyboard switch, copying a capture, F-key shortcuts and the on-screen keyboard on touch devices.
10. The UI makes no request outside the agent and the viewer: fonts and icons are built in. No native browser widgets.

### Privacy
11. Pictures for the tiles and the activity log stay on this computer, behind the same access key as the live picture. Both are erased when the iPhone is removed or the account closes. Pictures are memory only. The log is too, unless the owner turns on "Guardar el registro en este equipo" (Ajustes, off by default, only on the computer): then it survives quitting, in a private file per iPhone, and turning it off deletes the files.
    Owner: "sobre lo del registro de actividad, depronto no es necesarios pero si abra cosas importantes que si se quieran guardar asi que debemos tener una opcion de momeria o algo similar para el que lo necesite".
12. The activity log says what happened, never what was typed, copied or shown, nor where it was tapped. For secrets: the name and the outcome only.

### Automatic unlock (criterion 12 of `../multi-device/spec.md`)
13. Off by default, chosen per iPhone, and turning it on asks for that iPhone's PIN and warns that whoever controls the AI can get in. It is set only on the computer that runs the app.
14. When an AI action finds the iPhone locked, it is unlocked first. A tap or text aimed at the locked screen is not carried out: the AI is told to look again.
15. The PIN lives only in the OS key store. It never reaches the AI, the MCP, the panel, a log or a file. Turning the option off or removing the iPhone deletes it.
16. The PIN is typed at most once per lock, even if the app restarts. A failure is shown and not repeated. It is never typed when the agent cannot tell that the iPhone is locked.

## Not in 2.0
Working Automatizar or Asistente, alerts, several live videos, fps outside Control, symbol typing by keyboard layout (secrets with symbols stay pasted, as decided), alphanumeric passcodes.
Not shown because no data exists: the mockup's "Usado hace 2 días" and per-secret approval rules.
