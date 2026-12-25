export const settings = {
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
  qr: { es: 'Código QR de acceso', en: 'Access QR code', pt: 'Código QR de acesso' },
  scan: { es: 'Escanea con el móvil (inicia sesión sola)', en: 'Scan with your phone (signs in automatically)', pt: 'Escaneie com o celular (entra automaticamente)' },
  remote_steps: {
    es: 'En el Android: instala Tailscale con la misma cuenta, abre la dirección y pega la clave, o escanea el QR.',
    en: 'On Android: install Tailscale with the same account, open the address and paste the key, or scan the QR.',
    pt: 'No Android: instale o Tailscale com a mesma conta, abra o endereço e cole a chave, ou escaneie o QR.'
  },
  perm_hint: { es: 'Si dice "access denied", ejecuta una vez:', en: 'If it says "access denied", run once:', pt: 'Se disser "access denied", execute uma vez:' },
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
  ai_privacy: { es: 'La IA ve todo lo que hay en pantalla. No apruebes sus acciones automáticamente si hay chats o bancos abiertos.', en: 'The AI sees everything on screen. Do not auto-approve its actions while chats or banking apps are open.', pt: 'A IA vê tudo na tela. Não aprove as ações automaticamente com chats ou bancos abertos.' },
  connection_of: { es: 'Conexión de {name}', en: 'Connection of {name}', pt: 'Conexão de {name}' },
  pair_hint_named: {
    es: 'Una sola vez, con {name} conectado por cable. Después podrás conectar sin él.',
    en: 'Once, with {name} plugged in. Afterwards you can connect without the cable.',
    pt: 'Uma única vez, com {name} no cabo. Depois você conecta sem ele.'
  }
} as const;
