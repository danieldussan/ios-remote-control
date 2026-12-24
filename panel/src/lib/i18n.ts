export type Lang = 'es' | 'en' | 'pt';

const T = {
  app: { es: 'Ares Connect', en: 'Ares Connect', pt: 'Ares Connect' },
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
  devmode_error_d: {
    es: 'Desbloquea el iPhone, revisa el cable y vuelve a intentarlo.',
    en: 'Unlock the iPhone, check the cable and try again.',
    pt: 'Desbloqueie o iPhone, confira o cabo e tente novamente.'
  },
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
  steps: { es: 'Pasos', en: 'Steps', pt: 'Passos' },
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
  unreachable_d: {
    es: 'Desbloquéalo y comprueba que esté en tu Tailscale, o conéctalo por cable.',
    en: 'Unlock it and check that it is in your Tailscale, or plug in the cable.',
    pt: 'Desbloqueie e confira se está no seu Tailscale, ou conecte o cabo.'
  },
  reconnecting_t: { es: 'Reconectando…', en: 'Reconnecting…', pt: 'Reconectando…' },
  unsupported_t: { es: 'iOS no compatible', en: 'Unsupported iOS', pt: 'iOS não compatível' },
  unsupported_d: { es: 'Actualiza iOS en el iPhone y vuelve a conectarlo.', en: 'Update iOS on the iPhone and connect it again.', pt: 'Atualize o iOS no iPhone e conecte novamente.' },
  error_t: { es: 'Algo falló', en: 'Something went wrong', pt: 'Algo deu errado' },
  error_d: {
    es: 'Reintenta. Si sigue igual, desconecta y vuelve a conectar el iPhone.',
    en: 'Try again. If it persists, unplug the iPhone and plug it back in.',
    pt: 'Tente novamente. Se continuar, desconecte e conecte o iPhone de novo.'
  },
  link_cut_t: { es: 'Se cortó la conexión con el iPhone', en: 'The connection to the iPhone dropped', pt: 'A conexão com o iPhone caiu' },
  link_cut_d: {
    es: 'Por red, usa el mismo Wi-Fi que este equipo: con datos móviles suele fallar. O conecta el cable.',
    en: 'Over the network, use the same Wi-Fi as this computer: mobile data often fails. Or plug in the cable.',
    pt: 'Pela rede, use o mesmo Wi-Fi deste computador: com dados móveis costuma falhar. Ou conecte o cabo.'
  },
  action_failed: { es: 'No se pudo completar. Vuelve a intentarlo.', en: "That didn't work. Try again.", pt: 'Não deu certo. Tente novamente.' },
  technical: { es: 'Detalles técnicos', en: 'Technical details', pt: 'Detalhes técnicos' },
  retry: { es: 'Reintentar', en: 'Retry', pt: 'Tentar novamente' },
  connected: { es: 'Conectado', en: 'Connected', pt: 'Conectado' },
  disconnected: { es: 'Sin conexión', en: 'Not connected', pt: 'Sem conexão' },
  restart_viewer: { es: 'Reiniciar visor', en: 'Restart viewer', pt: 'Reiniciar visualizador' },
  settings: { es: 'Conexión', en: 'Connection', pt: 'Conexão' },
  mode: { es: 'Modo', en: 'Mode', pt: 'Modo' },
  mode_auto: { es: 'Automático', en: 'Automatic', pt: 'Automático' },
  mode_auto_d: { es: 'USB si está conectado; si no, por red', en: 'USB when plugged in, otherwise the network', pt: 'USB quando conectado; senão, pela rede' },
  mode_usb: { es: 'USB', en: 'USB', pt: 'USB' },
  mode_usb_d: { es: 'Lo más rápido y estable', en: 'The fastest and most stable', pt: 'O mais rápido e estável' },
  mode_network: { es: 'Red', en: 'Network', pt: 'Rede' },
  mode_network_d: { es: 'Por Tailscale, sin cable', en: 'Over Tailscale, no cable', pt: 'Via Tailscale, sem cabo' },
  host: { es: 'IP o nombre del iPhone', en: 'iPhone IP or name', pt: 'IP ou nome do iPhone' },
  port: { es: 'Puerto', en: 'Port', pt: 'Porta' },
  advanced: { es: 'Avanzado', en: 'Advanced', pt: 'Avançado' },
  peers: { es: 'iPhone en tu Tailscale', en: 'iPhones in your Tailscale', pt: 'iPhones no seu Tailscale' },
  online: { es: 'En línea', en: 'Online', pt: 'Online' },
  offline: { es: 'Desconectado', en: 'Offline', pt: 'Offline' },
  pair: { es: 'Emparejar por USB', en: 'Pair over USB', pt: 'Parear por USB' },
  pair_hint: {
    es: 'Una sola vez, con el iPhone por cable. Después podrás conectar sin él.',
    en: 'Once, with the iPhone plugged in. Afterwards you can connect without the cable.',
    pt: 'Uma única vez, com o iPhone no cabo. Depois você conecta sem ele.'
  },
  paired: { es: 'Emparejado', en: 'Paired', pt: 'Pareado' },
  not_paired: { es: 'Sin emparejar', en: 'Not paired', pt: 'Não pareado' },
  loading: { es: 'Cargando…', en: 'Loading…', pt: 'Carregando…' },
  save: { es: 'Guardar y conectar', en: 'Save and connect', pt: 'Salvar e conectar' },
  close: { es: 'Cerrar', en: 'Close', pt: 'Fechar' },
  cancel: { es: 'Cancelar', en: 'Cancel', pt: 'Cancelar' },
  key_t: { es: 'Entrar desde este dispositivo', en: 'Access from this device', pt: 'Entrar por este dispositivo' },
  key_d: {
    es: 'Pega la clave de acceso que aparece en la app de escritorio (Conexión → Acceso remoto).',
    en: 'Paste the access key shown in the desktop app (Connection → Remote access).',
    pt: 'Cole a chave de acesso exibida no app de desktop (Conexão → Acesso remoto).'
  },
  key: { es: 'Clave de acceso', en: 'Access key', pt: 'Chave de acesso' },
  enter: { es: 'Entrar', en: 'Enter', pt: 'Entrar' },
  bad_key: { es: 'Clave incorrecta. Cópiala de nuevo desde la app.', en: 'Wrong key. Copy it again from the app.', pt: 'Chave incorreta. Copie novamente do app.' },
  remote: { es: 'Acceso remoto', en: 'Remote access', pt: 'Acesso remoto' },
  remote_d: {
    es: 'Controla el iPhone desde otro dispositivo de tu Tailscale (por ejemplo, tu Android) con HTTPS.',
    en: 'Control the iPhone from another device on your Tailscale (e.g. your Android) over HTTPS.',
    pt: 'Controle o iPhone de outro dispositivo do seu Tailscale (por exemplo, seu Android) via HTTPS.'
  },
  no_tailscale: { es: 'Tailscale no está activo en este equipo. Ábrelo e inicia sesión.', en: 'Tailscale is not running on this computer. Open it and sign in.', pt: 'O Tailscale não está ativo neste computador. Abra e entre.' },
  remote_on: { es: 'Activar acceso remoto', en: 'Enable remote access', pt: 'Ativar acesso remoto' },
  remote_off: { es: 'Desactivar acceso remoto', en: 'Disable remote access', pt: 'Desativar acesso remoto' },
  remote_active: { es: 'Acceso remoto activo', en: 'Remote access on', pt: 'Acesso remoto ativo' },
  remote_url: { es: 'Dirección', en: 'Address', pt: 'Endereço' },
  copy: { es: 'Copiar', en: 'Copy', pt: 'Copiar' },
  copied: { es: 'Copiado', en: 'Copied', pt: 'Copiado' },
  show: { es: 'Mostrar', en: 'Show', pt: 'Mostrar' },
  hide: { es: 'Ocultar', en: 'Hide', pt: 'Ocultar' },
  qr: { es: 'Código QR de acceso', en: 'Access QR code', pt: 'Código QR de acesso' },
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
  },
  account: { es: 'Cuenta', en: 'Account', pt: 'Conta' },
  account_checking: { es: 'Verificando tu cuenta…', en: 'Checking your account…', pt: 'Verificando sua conta…' },
  signed_out_t: { es: 'Inicia sesión con tu cuenta de Ares', en: 'Sign in with your Ares account', pt: 'Entre com sua conta Ares' },
  signed_out_d: {
    es: 'Usa la misma cuenta del panel. Se abre tu navegador y vuelves aquí.',
    en: 'Use the same account as the dashboard. Your browser opens and you come back here.',
    pt: 'Use a mesma conta do painel. O navegador abre e você volta aqui.'
  },
  sign_in: { es: 'Iniciar sesión', en: 'Sign in', pt: 'Entrar' },
  signing_in_t: { es: 'Continúa en tu navegador', en: 'Continue in your browser', pt: 'Continue no navegador' },
  signing_in_d: {
    es: 'Termina de iniciar sesión allí. Esta pantalla avanza sola.',
    en: 'Finish signing in there. This screen moves on by itself.',
    pt: 'Termine de entrar lá. Esta tela avança sozinha.'
  },
  copy_link: { es: 'Copiar enlace', en: 'Copy link', pt: 'Copiar link' },
  start_again: { es: 'Empezar de nuevo', en: 'Start again', pt: 'Começar de novo' },
  inactive_t: { es: 'Tu organización no tiene una suscripción activa', en: "Your organization doesn't have an active subscription", pt: 'Sua organização não tem uma assinatura ativa' },
  inactive_d: {
    es: 'Ares Connect viene incluido en cualquier plan y en la prueba gratis.',
    en: 'Ares Connect is included in every plan and in the free trial.',
    pt: 'O Ares Connect está incluído em qualquer plano e no teste grátis.'
  },
  contact: { es: 'Activar mi plan', en: 'Activate my plan', pt: 'Ativar meu plano' },
  check_again: { es: 'Ya la activé', en: "I've activated it", pt: 'Já ativei' },
  change_account: { es: 'Cambiar de cuenta', en: 'Switch account', pt: 'Trocar de conta' },
  suspended_t: { es: 'Tu organización está suspendida', en: 'Your organization is suspended', pt: 'Sua organização está suspensa' },
  suspended_d: {
    es: 'Habla con quien administra tu cuenta o entra con otra.',
    en: 'Talk to your account administrator or use another account.',
    pt: 'Fale com quem administra sua conta ou entre com outra.'
  },
  offline_t: { es: 'Conéctate a internet para verificar tu cuenta', en: 'Connect to the internet to check your account', pt: 'Conecte-se à internet para verificar sua conta' },
  offline_d: { es: 'Necesitamos comprobarla antes de continuar.', en: 'We need to check it before continuing.', pt: 'Precisamos verificá-la antes de continuar.' },
  local_only: {
    es: 'Hazlo en el equipo donde está instalada la app.',
    en: 'Do this on the computer where the app is installed.',
    pt: 'Faça isso no computador onde o app está instalado.'
  },
  grace: { es: 'Sin verificar. Funciona hasta {date}', en: 'Not verified. Works until {date}', pt: 'Sem verificação. Funciona até {date}' },
  signed_in: { es: 'Sesión iniciada. Plan activo.', en: 'Signed in. Plan active.', pt: 'Sessão iniciada. Plano ativo.' },
  sign_out: { es: 'Cerrar sesión', en: 'Sign out', pt: 'Sair' },
  sign_out_confirm: {
    es: '¿Cerrar sesión? El control del iPhone se detiene hasta que vuelvas a entrar.',
    en: 'Sign out? iPhone control stops until you sign in again.',
    pt: 'Sair? O controle do iPhone para até você entrar de novo.'
  },
  update_t: { es: 'Versión {version} disponible', en: 'Version {version} available', pt: 'Versão {version} disponível' },
  update: { es: 'Actualizar', en: 'Update', pt: 'Atualizar' },
  later: { es: 'Después', en: 'Later', pt: 'Depois' },
  ai: { es: 'Conectar tu IA', en: 'Connect your AI', pt: 'Conectar sua IA' },
  ai_d: {
    es: 'Tu asistente puede ver la pantalla del iPhone, tocar, escribir y abrir apps (MCP). No se instala nada en el teléfono.',
    en: 'Your assistant can see the iPhone screen, tap, type and open apps (MCP). Nothing is installed on the phone.',
    pt: 'Seu assistente pode ver a tela do iPhone, tocar, digitar e abrir apps (MCP). Nada é instalado no telefone.'
  },
  ai_which: { es: '¿Qué asistente usas?', en: 'Which assistant do you use?', pt: 'Qual assistente você usa?' },
  ai_terminal: { es: 'Ejecuta esto en una terminal:', en: 'Run this in a terminal:', pt: 'Execute isto em um terminal:' },
  ai_file: { es: 'Añade esto a este archivo (si ya tiene "mcpServers", agrega solo "iphone"):', en: 'Add this to this file (if it already has "mcpServers", add only "iphone"):', pt: 'Adicione isto a este arquivo (se já tiver "mcpServers", adicione só "iphone"):' },
  ai_config: { es: 'Añade esta configuración en tu cliente MCP:', en: 'Add this configuration to your MCP client:', pt: 'Adicione esta configuração no seu cliente MCP:' },
  ai_installer: { es: 'Con esta instalación, ejecuta este comando en una terminal (registra Claude Code):', en: 'With this install, run this command in a terminal (registers Claude Code):', pt: 'Com esta instalação, execute este comando em um terminal (registra o Claude Code):' },
  ai_then: { es: 'Reinicia el asistente, deja esta app abierta para ver lo que hace y pídele, por ejemplo:', en: 'Restart the assistant, keep this app open to watch it and ask, for example:', pt: 'Reinicie o assistente, deixe este app aberto para ver o que ele faz e peça, por exemplo:' },
  ai_example: { es: 'Mira la pantalla de mi iPhone y dime qué notificaciones hay.', en: 'Look at my iPhone screen and tell me which notifications there are.', pt: 'Olhe a tela do meu iPhone e diga quais notificações há.' },
  ai_privacy: { es: 'La IA ve todo lo que hay en pantalla. No apruebes sus acciones automáticamente si hay chats o bancos abiertos.', en: 'The AI sees everything on screen. Do not auto-approve its actions while chats or banking apps are open.', pt: 'A IA vê tudo na tela. Não aprove as ações automaticamente com chats ou bancos abertos.' }
} as const;

export type Key = keyof typeof T;

export function detectLang(): Lang {
  const l = (typeof navigator !== 'undefined' ? navigator.language : 'es').slice(0, 2);
  return l === 'en' || l === 'pt' ? l : 'es';
}

export const t = (lang: Lang, k: Key): string => T[k][lang];

export const isKey = (k: string): k is Key => Object.hasOwn(T, k);
