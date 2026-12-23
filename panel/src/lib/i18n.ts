export type Lang = 'es' | 'en' | 'pt';

const T = {
  app: { es: 'iOS Remote Control', en: 'iOS Remote Control', pt: 'iOS Remote Control' },
  connecting_agent: { es: 'Conectando con el agente…', en: 'Connecting to the agent…', pt: 'Conectando ao agente…' },
  agent_down: { es: 'No se puede hablar con el agente. Reintentando…', en: "Can't reach the agent. Retrying…", pt: 'Não foi possível falar com o agente. Tentando…' },
  starting: { es: 'Iniciando…', en: 'Starting…', pt: 'Iniciando…' },
  no_usbmuxd_t: { es: 'Falta el servicio USB de Apple', en: 'Apple USB service missing', pt: 'Falta o serviço USB da Apple' },
  no_usbmuxd_d: {
    es: 'Windows: instala iTunes o "Apple Devices". Linux: instala y arranca el paquete usbmuxd.',
    en: 'Windows: install iTunes or "Apple Devices". Linux: install and start the usbmuxd package.',
    pt: 'Windows: instale o iTunes ou "Apple Devices". Linux: instale e inicie o pacote usbmuxd.'
  },
  no_device_t: { es: 'Conecta tu iPhone', en: 'Connect your iPhone', pt: 'Conecte seu iPhone' },
  no_device_d: { es: 'Usa un cable USB y desbloquea el teléfono.', en: 'Use a USB cable and unlock the phone.', pt: 'Use um cabo USB e desbloqueie o telefone.' },
  not_trusted_t: { es: 'Confía en este equipo', en: 'Trust this computer', pt: 'Confie neste computador' },
  not_trusted_d: { es: 'En el iPhone toca "Confiar" e introduce tu código.', en: 'On the iPhone tap "Trust" and enter your passcode.', pt: 'No iPhone toque em "Confiar" e digite seu código.' },
  ready_t: { es: 'Falta activar el modo desarrollador', en: 'Developer Mode is off', pt: 'O modo desenvolvedor está desativado' },
  ready_d: {
    es: 'Es necesario para ver y controlar la pantalla. Te guiamos paso a paso; el iPhone se reiniciará una vez.',
    en: 'It is required to view and control the screen. We will guide you; the iPhone restarts once.',
    pt: 'É necessário para ver e controlar a tela. Vamos guiar você; o iPhone reinicia uma vez.'
  },
  activate: { es: 'Activar modo desarrollador', en: 'Enable Developer Mode', pt: 'Ativar modo desenvolvedor' },
  settings_t: { es: 'Actívalo en el iPhone', en: 'Turn it on in the iPhone', pt: 'Ative no iPhone' },
  settings_d: {
    es: 'Ajustes → Privacidad y seguridad → Modo desarrollador. Actívalo y toca "Reiniciar".',
    en: 'Settings → Privacy & Security → Developer Mode. Turn it on and tap "Restart".',
    pt: 'Ajustes → Privacidade e segurança → Modo desenvolvedor. Ative e toque em "Reiniciar".'
  },
  rebooting_t: { es: 'El iPhone se está reiniciando', en: 'The iPhone is restarting', pt: 'O iPhone está reiniciando' },
  rebooting_d: { es: 'Espera, vamos a reconectar solos.', en: 'Hold on, we will reconnect automatically.', pt: 'Aguarde, vamos reconectar sozinhos.' },
  locked_t: { es: 'Desbloquea el iPhone', en: 'Unlock the iPhone', pt: 'Desbloqueie o iPhone' },
  locked_d: { es: 'Tras reiniciar, iOS pide el código una vez.', en: 'After a restart iOS asks for your passcode once.', pt: 'Após reiniciar, o iOS pede o código uma vez.' },
  confirm_t: { es: 'Confirma en el iPhone', en: 'Confirm on the iPhone', pt: 'Confirme no iPhone' },
  confirm_d: { es: 'Toca "Activar" en el aviso del modo desarrollador.', en: 'Tap "Turn On" in the Developer Mode prompt.', pt: 'Toque em "Ativar" no aviso do modo desenvolvedor.' },
  step_settings: { es: 'Ajustes', en: 'Settings', pt: 'Ajustes' },
  step_reboot: { es: 'Reinicio', en: 'Restart', pt: 'Reinício' },
  step_unlock: { es: 'Desbloqueo', en: 'Unlock', pt: 'Desbloqueio' },
  step_confirm: { es: 'Confirmar', en: 'Confirm', pt: 'Confirmar' },
  working_t: { es: 'Preparando el iPhone…', en: 'Preparing the iPhone…', pt: 'Preparando o iPhone…' },
  mounting_t: { es: 'Preparando herramientas de desarrollo…', en: 'Preparing developer tools…', pt: 'Preparando ferramentas de desenvolvimento…' },
  mounting_d: { es: 'La primera vez descarga una imagen; puede tardar un minuto.', en: 'The first time it downloads an image; it may take a minute.', pt: 'Na primeira vez baixa uma imagem; pode levar um minuto.' },
  viewer_t: { es: 'Abriendo el visor…', en: 'Opening the viewer…', pt: 'Abrindo o visualizador…' },
  connecting_t: { es: 'Conectando por red…', en: 'Connecting over the network…', pt: 'Conectando pela rede…' },
  unreachable_t: { es: 'No se alcanza el iPhone', en: "Can't reach the iPhone", pt: 'Não foi possível alcançar o iPhone' },
  reconnecting_t: { es: 'Reconectando…', en: 'Reconnecting…', pt: 'Reconectando…' },
  unsupported_t: { es: 'iOS no compatible', en: 'Unsupported iOS', pt: 'iOS não compatível' },
  error_t: { es: 'Algo falló', en: 'Something went wrong', pt: 'Algo deu errado' },
  retry: { es: 'Reintentar', en: 'Retry', pt: 'Tentar novamente' },
  restart_viewer: { es: 'Reiniciar visor', en: 'Restart viewer', pt: 'Reiniciar visualizador' },
  settings: { es: 'Conexión', en: 'Connection', pt: 'Conexão' },
  mode_auto: { es: 'Automático (USB si hay cable, si no Tailscale)', en: 'Automatic (USB when plugged in, otherwise Tailscale)', pt: 'Automático (USB com cabo, senão Tailscale)' },
  mode_usb: { es: 'USB (iPhone conectado a este equipo)', en: 'USB (iPhone plugged into this computer)', pt: 'USB (iPhone conectado a este computador)' },
  mode_network: { es: 'Red / Tailscale (sin cable)', en: 'Network / Tailscale (no cable)', pt: 'Rede / Tailscale (sem cabo)' },
  host: { es: 'IP o nombre del iPhone', en: 'iPhone IP or name', pt: 'IP ou nome do iPhone' },
  port: { es: 'Puerto', en: 'Port', pt: 'Porta' },
  peers: { es: 'iPhone en tu Tailscale', en: 'iPhones in your Tailscale', pt: 'iPhones no seu Tailscale' },
  pick_peer: { es: 'Elegir…', en: 'Pick…', pt: 'Escolher…' },
  pair: { es: 'Emparejar por USB', en: 'Pair over USB', pt: 'Parear por USB' },
  pair_hint: {
    es: 'Una sola vez, con el iPhone por cable. Después podrás conectar sin él.',
    en: 'Once, with the iPhone plugged in. Afterwards you can connect without the cable.',
    pt: 'Uma única vez, com o iPhone no cabo. Depois você conecta sem ele.'
  },
  paired: { es: 'Emparejado', en: 'Paired', pt: 'Pareado' },
  not_paired: { es: 'Sin emparejar', en: 'Not paired', pt: 'Não pareado' },
  save: { es: 'Guardar y conectar', en: 'Save and connect', pt: 'Salvar e conectar' },
  close: { es: 'Cerrar', en: 'Close', pt: 'Fechar' },
  login_t: { es: 'Acceso protegido', en: 'Protected access', pt: 'Acesso protegido' },
  login_d: { es: 'Pega la clave de acceso que aparece en la app de escritorio (Conexión → Acceso remoto).', en: 'Paste the access key shown in the desktop app (Connection → Remote access).', pt: 'Cole a chave de acesso exibida no app de desktop (Conexão → Acesso remoto).' },
  key: { es: 'Clave de acceso', en: 'Access key', pt: 'Chave de acesso' },
  enter: { es: 'Entrar', en: 'Sign in', pt: 'Entrar' },
  bad_key: { es: 'Clave incorrecta', en: 'Wrong key', pt: 'Chave incorreta' },
  remote: { es: 'Acceso remoto', en: 'Remote access', pt: 'Acesso remoto' },
  remote_d: {
    es: 'Controla el iPhone desde otro dispositivo de tu Tailscale (por ejemplo, tu Android) con HTTPS.',
    en: 'Control the iPhone from another device on your Tailscale (e.g. your Android) over HTTPS.',
    pt: 'Controle o iPhone de outro dispositivo do seu Tailscale (por exemplo, seu Android) via HTTPS.'
  },
  no_tailscale: { es: 'Tailscale no está activo en este equipo.', en: 'Tailscale is not running on this computer.', pt: 'O Tailscale não está ativo neste computador.' },
  remote_on: { es: 'Activar acceso remoto', en: 'Enable remote access', pt: 'Ativar acesso remoto' },
  remote_off: { es: 'Desactivar', en: 'Disable', pt: 'Desativar' },
  remote_active: { es: 'Acceso remoto activo', en: 'Remote access on', pt: 'Acesso remoto ativo' },
  remote_url: { es: 'Dirección', en: 'Address', pt: 'Endereço' },
  copy: { es: 'Copiar', en: 'Copy', pt: 'Copiar' },
  copied: { es: 'Copiado', en: 'Copied', pt: 'Copiado' },
  show: { es: 'Mostrar', en: 'Show', pt: 'Mostrar' },
  hide: { es: 'Ocultar', en: 'Hide', pt: 'Ocultar' },
  scan: { es: 'Escanea con el móvil (inicia sesión sola)', en: 'Scan with your phone (signs in automatically)', pt: 'Escaneie com o celular (entra automaticamente)' },
  remote_steps: {
    es: 'En el Android: instala Tailscale con la misma cuenta, abre la dirección y pega la clave, o escanea el QR.',
    en: 'On Android: install Tailscale with the same account, open the address and paste the key, or scan the QR.',
    pt: 'No Android: instale o Tailscale com a mesma conta, abra o endereço e cole a chave, ou escaneie o QR.'
  },
  perm_hint: { es: 'Si dice "access denied", ejecuta una vez:', en: 'If it says "access denied", run once:', pt: 'Se disser "access denied", execute uma vez:' },
  keep_awake: {
    es: 'Consejo: pon el Bloqueo automático del iPhone en "Nunca" mientras lo controlas.',
    en: 'Tip: set the iPhone Auto-Lock to "Never" while you control it.',
    pt: 'Dica: defina o Bloqueio automático do iPhone como "Nunca" enquanto o controla.'
  }
} as const;

export type Key = keyof typeof T;

export function detectLang(): Lang {
  const l = (typeof navigator !== 'undefined' ? navigator.language : 'es').slice(0, 2);
  return l === 'en' || l === 'pt' ? l : 'es';
}

export const t = (lang: Lang, k: Key): string => T[k][lang];

export const isKey = (k: string): k is Key => k in T;
