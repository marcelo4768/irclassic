# Mis cambios en Halloy

> Resumen del estado actual del fork, comparado con la base de Halloy que está en `origin/main`.
> Incluye los 3 commits locales y los cambios que todavía no están commiteados.
> Fecha de revisión: 04/12/2026.

## Resumen rápido

Este fork convierte a Halloy en un cliente IRC con una interfaz mucho más compacta y personalizable: ventana sin marco con esquinas redondeadas, panel derecho unificado (usuarios/emojis/buffers/lista de canales), ajustes rápidos dentro de la app, temas de 3 colores, fondos de chat, reacciones, traducción local, filtro de mensajes privados y gestión de servidores desde la interfaz.

## 1. Cambios visuales

### Ventana y estructura general
- Ventana sin decoración nativa, con fondo transparente, esquinas redondeadas (24 px) y borde sutil.
- Controles de ventana propios: minimizar, maximizar y cerrar.
- Se puede arrastrar la ventana desde la barra superior del panel derecho y redimensionar desde las esquinas.
- Clic derecho sobre el botón de maximizar alterna pantalla completa.
- Los botones de la ventana se pueden ocultar automáticamente hasta pasar el mouse por encima.

### Panel derecho unificado
- Reemplaza la lista de usuarios clásica por un panel con varios modos:
  - **Nicks** (usuarios del canal).
  - **Emojis** (selector con categorías, búsqueda y recientes).
  - **Buffers** (servidores, canales y mensajes privados abiertos).
  - **Channel List** (resultados de `/LIST` del servidor).
  - **Oculto**.
- El panel se puede mostrar/ocultar automáticamente al pasar el mouse, o quedar fijado.
- Tiene búsqueda integrada, colores de no leído/highlight y menús contextuales.
- En la lista de buffers:
  - Clic izquierdo abre el buffer.
  - Clic derecho abre menú (conectar/desconectar, Channel List, limpiar, cerrar, etc.).
  - Clic medio quita el servidor del panel.

### Interacciones del botón de emojis
- **Clic izquierdo:** abre el selector de emojis.
- **Clic medio:** abre la lista de usuarios.
- **Clic derecho:** abre la lista de servidores/buffers.
- **Mantener clic derecho 1 segundo:** abre los ajustes rápidos.
- **Rueda del mouse:** cambia entre los modos del panel.

### Chat y mensajes
- Estilo de mensajes tipo burbuja, con burbujas redondeadas y separación configurable.
- Se puede alternar entre estilo burbuja y estilo compacto.
- Colores personalizados para menciones, mensajes propios y acciones.
- El área del chat puede tener:
  - Fondo de color personalizado.
  - Imagen de fondo (wallpaper).
  - Esquinas redondeadas y recorte.
- Banner de tema del canal con botón de ojo:
  - Clic: expande/contrae.
  - Mantener presionado: oculta el banner.
- Las tarjetas de preview de enlaces tienen barra superior con dominio, botón **Open in Browser** y botón para cerrar/ocultar el preview.
- Si un preview no tiene imagen, se muestra un placeholder con el dominio en lugar de quedar vacío.

### Temas, fuentes y tamaños
- Panel de ajustes rápidos con tres categorías: **Appearance**, **Messages** y **Settings**.
- Temas predefinidos con nombres como Default Gold, Nordic Ice, Emerald Night, Sakura Dark, Amber Charcoal, Midnight Violet, Ocean Slate y Obsidian Mint.
- Editor de tema de 3 colores: fondo, burbuja y acento, con generación aleatoria.
- Selector de fuente del sistema en vivo.
- Tamaño de fuente por presets (Minimal, Small, Normal, Large, Enormous) o valor personalizado.
- Color de fuente por presets o HEX personalizado.
- Escala general de la app (Size App) por presets o valor personalizado.
- Barra de canales recientes arriba del input cuando el campo está vacío.

### Barra lateral y menús
- La barra lateral se puede ocultar por completo.
- Su posición se puede cambiar entre izquierda, derecha, arriba y abajo.
- El menú de usuario de la barra lateral incluye accesos a:
  - Command Bar.
  - Cambiar posición de la barra.
  - Subir imagen a ImgBB.
  - Mostrar/ocultar lista de nicks.
  - Settings.
  - Cambiar estilo de mensajes.
  - Fuentes.
  - Logs.
- Hay botón de guardado rápido cuando se está editando la configuración.
- La lista de canales también aparece en el menú contextual de la barra lateral.

## 2. Funciones nuevas o ampliadas

### Ajustes rápidos dentro de la app
Permite cambiar y guardar sin editar archivos a mano:
- Temas y colores personalizados.
- Fuentes, tamaños y colores de texto.
- Wallpaper del chat.
- Auto-ocultar panel y botones.
- Layout tiling (abrir buffers en paneles nuevos o reemplazar el actual).
- Barra de canales recientes.
- Icono de búsqueda.
- Estilo de mensajes.
- Previews de enlaces.
- Banner de tema.
- Nick en el input.
- Indicador de escritura.
- Badges de apodos.
- Reacciones.
- Traducción.
- Mensajes de servidor.
- Filtro de mensajes privados.
- Gestión de usuarios ignorados.
- Cambio de nick.
- Alta de servidores.
- API key de ImgBB.
- Editor de configuración y logs.

### Servidores y canales
- Formulario para agregar servidores desde la interfaz con: nombre, dirección, puerto, nick, canales, autoconectar, TLS, WebSocket, delay, usuario/contraseña SASL y comando posterior a la conexión.
- Se pueden eliminar servidores desde la interfaz.
- Menú contextual de servidor para conectar, desconectar, abrir Channel List, limpiar buffer o cerrarlo del panel.
- Channel List integrada en el panel derecho, con búsqueda y apertura directa de canales.
- Al iniciar, el fork puede abrir automáticamente el primer canal del primer servidor conectado.
- Acciones de clic configuradas por defecto para abrir canales/consultas reemplazando el panel actual.

### Emojis y reacciones
- Selector de emojis completo con:
  - Categorías (Smileys, People, Animals, Food, Travel, Activities, Objects, Symbols).
  - Búsqueda.
  - Recientes.
- Los emojis recientes se guardan en disco.
- En recientes:
  - Clic medio elimina el emoji de recientes.
  - Clic derecho salta a la categoría del emoji.
- Se pueden agregar reacciones a mensajes desde el menú contextual.
- Las reacciones se envían por IRC cuando el servidor las soporta y también se guardan localmente para mostrarlas en la burbuja.
- Función de reacciones activable/desactivable desde ajustes.

### Traducción local
- Traducción integrada usando `argos-translate` instalado en el sistema.
- En mensajes recibidos: opción **Traducir** en el menú contextual (inglés → español).
- En el input: prefijo `!en ` para traducir el texto (español → inglés) antes de enviarlo.
- El menú de usuario de la barra lateral puede traducir y enviar el borrador actual con clic derecho.
- Si `argos-translate` no está instalado, la app muestra un aviso.
- La función se puede activar/desactivar desde ajustes.

### Mensajes privados y notificaciones
- Filtro de mensajes privados con tres modos:
  - **Allow:** se permiten todos.
  - **Ask:** los mensajes nuevos piden aceptar o rechazar.
  - **Block:** se bloquean y se eliminan las conversaciones privadas.
- En modo Block también se suprimen las notificaciones de mensajes privados.
- En Linux se actualiza el badge de mensajes privados no leídos usando Unity LauncherEntry.

### Usuarios ignorados
- Se puede ignorar/dejar de ignorar desde el menú contextual.
- Pantalla de gestión de usuarios ignorados con búsqueda y filtro por servidor.
- Limpieza automática configurable: nunca, 1 día, 7 días o 30 días.
- Botón para limpiar toda la lista.
- Las reglas se sincronizan con la sección `ignore` de la configuración de Halloy.

### Input y edición de mensajes
- Barra de canales/consultas recientes cuando el input está vacío.
- Clic en un canal/PM reciente para abrirlo; clic medio para cerrarlo.
- Colores distintos para canales con no leídos o highlights.
- Botón de enviar externo junto al selector de emojis.
- Pegado con clic medio de texto o imágenes.
- Soporte de multilínea y autoformato.
- Inserción de emojis directamente en el input.
- Completado y navegación con teclado mejorados.

### Mensajes: menú contextual ampliado
Incluye acciones como:
- Whois / Whowas.
- Buscar mensajes.
- Ignorar / dejar de ignorar.
- Mensaje privado.
- Dar/quitar op o voice.
- Enviar archivo.
- Copiar/abrir URL.
- Ocultar/mostrar preview.
- Copiar canal.
- Abrir canal en panel nuevo, ventana nueva, reemplazar panel o intercambiar panel.
- Eliminar mensaje / reenviar mensaje.
- Copiar mensaje.
- Traducir.
- Copiar redacción.
- Responder.
- Agregar reacción.
- Redactar mensaje / ocultar con redacción.
- Mostrar mensaje redactado.

### Configuración y persistencia
- La configuración del usuario se combina con una configuración por defecto propia del fork, así no hace falta tener todas las claves escritas.
- Valores por defecto destacados del fork:
  - Sidebar abajo y con icono principal oculto.
  - Fuente grande (24).
  - Lista de nicks desactivada por defecto.
  - Banner de tema desactivado por defecto.
  - Scrollbar y tooltips ocultos.
  - Spacing tipo burbuja.
  - Previews desactivados.
  - Mensajes internos y de servidor desactivados.
  - Acciones de clic que reemplazan el panel actual.
- El editor de configuración permite guardar cambios y recargar.
- Al cambiar la fuente o el tamaño, se reprocesa el historial para aplicar el nuevo formato.
- Muchas preferencias se guardan en archivos separados dentro de la carpeta de datos de Halloy, por ejemplo:
  - `custom_theme.txt`
  - `custom_font_color.txt`
  - `custom_chat_colors.txt`
  - `wallpaper.txt`
  - `buttons_auto_hide.txt`
  - `search_icon_enabled.txt`
  - `feature_flags.txt`
  - `allow_messages_filter.txt`
  - `ignore_auto_clear.txt`
  - `ignored_users_meta.txt`
  - `recent_emojis.txt`
  - `bubble_emojis.txt`
  - `imgbb_api_key.txt`

### Extras
- Subida de imágenes a ImgBB desde la barra lateral, con API key configurable.
- Logs accesibles desde el menú y desde ajustes.
- Previews con botón para abrir en el navegador y para ocultarlas.
- Notificaciones de mensajes privados respetan el filtro de privados.
- La app recuerda y restaura el tema personalizado y los colores de chat.

## 3. Comparación técnica breve

- Base de comparación: `origin/main` (commit `e042298`).
- Rama local: `main`, 3 commits adelante de `origin/main`.
- Además hay 35 archivos modificados sin commitear en el árbol de trabajo.
- Archivos nuevos o muy modificados incluyen:
  - `src/buffer/right_panel.rs` (panel derecho).
  - `src/screen/dashboard.rs` (ajustes rápidos, temas, servidores, privados, ignorados).
  - `src/screen/dashboard/sidebar.rs` (menús y acciones de la barra lateral).
  - `src/buffer/input_view.rs` (pills de canales, emojis, traducción, pegado).
  - `src/buffer/scroll_view.rs` (reacciones y traducción de mensajes).
  - `src/buffer/channel.rs` y `src/buffer/channel/topic.rs` (panel derecho, banner de tema, wallpaper).
  - `src/main.rs` (ventana sin marco, badges, arranque, tema).
  - `data/src/config.rs` (configuración por defecto combinada).
  - `src/font.rs` (selector de fuentes del sistema).

## Nota

Este archivo es solo una referencia de cambios. No modifica el comportamiento de Halloy.
