# Spec: use the saved PIN in iOS passcode prompts inside apps

Owner's request, verbatim: [`note.md`](note.md). It wins over anything here.

**Why.** Linking a device in WhatsApp makes iOS ask for Face ID or the iPhone passcode. Remotely there is no Face ID,
so somebody types the PIN by hand although Ares Connect already has it.

**Seen on 2026-12-25** (real Face ID iPhone, iOS in Spanish): Face ID is tried first; then "Ingresa el código del iPhone para WAB 32 /
Desbloquea el teléfono para añadir un dispositivo.", with an X at the top left. The number pad is **not** in the screenshot.

## Acceptance criteria
1. The AI can ask "complete the confirmation" for one iPhone. The agent types that iPhone's saved PIN; the AI gets only done / not done and why.
2. The PIN is typed only while a source the app on screen cannot write says that the **system** passcode prompt is showing.
   Text or looks on screen are never proof. No source, a failed reading or a doubt: nothing is typed.
3. One attempt, with the same marker as the unlock: after a failure neither this nor the unlock types again, also after a restart,
   until the owner saves the PIN again. Seeing the iPhone unlocked does **not** allow another attempt here, because it is unlocked all along.
4. A separate option per iPhone, off by default, turned on only by the owner on this computer. It needs automatic unlock (that is
   where the PIN comes from) and goes off with it.
5. Every request shows in the activity log: who asked, and whether it was typed or why not.
6. The PIN is in no answer, log, status, file, thumbnail or AI transcript.
7. A person taking control before the PIN leaves stops it.
8. Before any design is built, the spike says whether criterion 2 can be met. If not, the feature is not built as is: the owner decides.

## Decisión del dueño (2026-12-25), reemplaza el límite "solo en el diálogo del sistema"
"Dejemos los asi, es responsabilidad de los usuarios cuidar su informacion nosotros somos una herramienta"

- Se construye sin comprobar que el diálogo sea el de iOS y sin aprobación por uso.
- Se mantiene: opción aparte por iPhone, apagada por defecto, un solo intento, visible en el registro de actividad,
  el PIN nunca llega a la IA.
- El interruptor avisa en una frase: una app que imite el diálogo recibiría el PIN.
- El spike queda sin terminar (ver spike.md): el diálogo real se distingue al cerrarse; no se probó al abrirse.
  El código del spike y sus features de `idevice` se quitan.
