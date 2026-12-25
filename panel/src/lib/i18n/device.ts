export const device = {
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
  err_bad_connection: { es: 'Para usar la red, primero empareja por USB e indica la dirección.', en: 'To use the network, pair over USB first and enter the address.', pt: 'Para usar a rede, pareie por USB primeiro e informe o endereço.' },
  connected: { es: 'Conectado', en: 'Connected', pt: 'Conectado' },
  disconnected: { es: 'Sin conexión', en: 'Not connected', pt: 'Sem conexão' },
  restart_viewer: { es: 'Reiniciar visor', en: 'Restart viewer', pt: 'Reiniciar visualizador' },
  keep_awake: {
    es: 'Consejo: pon el Bloqueo automático del iPhone en "Nunca" mientras lo controlas.',
    en: 'Tip: set the iPhone Auto-Lock to "Never" while you control it.',
    pt: 'Dica: defina o Bloqueio automático do iPhone como "Nunca" enquanto o controla.'
  },
  iphones: { es: 'Tus iPhone', en: 'Your iPhones', pt: 'Seus iPhones' },
  iphone_new: { es: 'iPhone nuevo', en: 'New iPhone', pt: 'Novo iPhone' },
  state_connected: { es: 'Conectado', en: 'Connected', pt: 'Conectado' },
  state_connecting: { es: 'Conectando…', en: 'Connecting…', pt: 'Conectando…' },
  state_attention: { es: 'Requiere atención', en: 'Needs attention', pt: 'Requer atenção' },
  state_disconnected: { es: 'Sin conexión', en: 'Not connected', pt: 'Sem conexão' },
  ai_busy: { es: 'IA', en: 'AI', pt: 'IA' },
  add: { es: 'Añadir', en: 'Add', pt: 'Adicionar' },
  rename: { es: 'Renombrar', en: 'Rename', pt: 'Renomear' },
  rename_save: { es: 'Guardar nombre', en: 'Save name', pt: 'Salvar nome' },
  remove: { es: 'Quitar', en: 'Remove', pt: 'Remover' },
  remove_confirm: {
    es: '¿Quitar {name}? Dejará de aparecer aquí. Puedes volver a añadirlo por cable.',
    en: 'Remove {name}? It will no longer show here. You can add it again over USB.',
    pt: 'Remover {name}? Ele deixará de aparecer aqui. Você pode adicioná-lo de novo pelo cabo.'
  },
  found_t: { es: 'Conectados por cable', en: 'Plugged in by cable', pt: 'Conectados por cabo' },
  found_empty: {
    es: 'No hay iPhones nuevos por cable. Conecta uno, desbloquéalo y vuelve a buscar.',
    en: 'No new iPhones on the cable. Plug one in, unlock it and search again.',
    pt: 'Não há iPhones novos no cabo. Conecte um, desbloqueie e busque de novo.'
  },
  found_prompt: { es: 'Hay un iPhone sin añadir conectado por cable.', en: 'An iPhone that is not added is plugged in.', pt: 'Há um iPhone não adicionado no cabo.' },
  search_again: { es: 'Buscar de nuevo', en: 'Search again', pt: 'Buscar de novo' },
  searching: { es: 'Buscando…', en: 'Searching…', pt: 'Buscando…' },
  limit_reached: {
    es: 'Llegaste al máximo de {limit} iPhones. Quita uno para añadir otro.',
    en: 'You reached the limit of {limit} iPhones. Remove one to add another.',
    pt: 'Você atingiu o máximo de {limit} iPhones. Remova um para adicionar outro.'
  },
  err_unknown_device: { es: 'Ese iPhone ya no está en la lista.', en: 'That iPhone is no longer on the list.', pt: 'Esse iPhone não está mais na lista.' },
  err_duplicate: { es: 'Ese iPhone ya está añadido.', en: 'That iPhone is already added.', pt: 'Esse iPhone já foi adicionado.' },
  err_bad_name: { es: 'El nombre debe tener entre 1 y 64 caracteres.', en: 'The name must be 1 to 64 characters long.', pt: 'O nome deve ter entre 1 e 64 caracteres.' }
} as const;
