# Usar el PIN guardado en las confirmaciones de iOS dentro de una app

Pendiente, pedido por el dueño (2026-12-25).

## Problema
Al vincular un dispositivo en WhatsApp, iOS pide Face ID o el código del iPhone. En remoto no hay
Face ID y el PIN de desbloqueo automático solo se usa en la pantalla de bloqueo, así que alguien tiene
que escribirlo a mano aunque Ares Connect ya lo tiene.

## Qué se quiere
Que la IA pueda pedir "completa la confirmación" y el agente escriba el PIN de ese iPhone, sin que la
IA vea el valor.

## Límites a respetar
- Solo en el diálogo de código del sistema, nunca en un campo de una app que imite ese diálogo.
- Un solo intento, con la misma marca que el desbloqueo.
- Opción aparte que el dueño activa por iPhone, visible en el registro de actividad.
- Antes de diseñar: comprobar si el agente puede distinguir el diálogo del sistema de una pantalla de la app.
