# rutex — editor LaTeX nativo

Objetivo: tener lo cómodo de Overleaf (abres el proyecto, escribes, se compila solo
y ves el PDF al lado) en una app nativa, rápida, ligera y que no deje nada corriendo
al cerrarse. Pensada para Omarchy (Arch + Hyprland, Wayland), pero sirve en cualquier Linux, y desde
la 0.2 también se empaqueta para macOS y Windows.

## Decisiones técnicas

| Pieza | Elección | Por qué |
|---|---|---|
| Lenguaje | Rust | Rápido, binario único, sin GC |
| Interfaz | GTK4 + libadwaita (`gtk4`, `libadwaita`) | Nativo en Wayland, sigue el modo oscuro de Omarchy, ya instalado en el sistema, ~60–120 MB de RAM |
| Editor | GtkSourceView 5 (`sourceview5`) | Resaltado LaTeX, deshacer, búsqueda, números de línea y modo Vim ya resueltos y probados |
| Visor PDF | Poppler (`poppler-rs`) | Ya instalado; renderiza a Cairo directamente |
| Motor TeX | TeX Live nativo + `latexmk` | TeX Live es lo que usa Overleaf: máxima compatibilidad con plantillas de TFM, biber, pdfLaTeX/XeLaTeX/LuaLaTeX |
| Docker | **No** | Ver más abajo |

### Por qué no Docker

- Cada compilación pagaría el arranque del contenedor (~0,5–1 s) o habría que dejar un
  contenedor vivo en segundo plano, justo lo que queremos evitar.
- Obliga a tener el demonio de Docker activo.
- Si la app se cierra mal, el contenedor puede quedar huérfano.
- En Arch, `pacman -S texlive-*` da TeX Live actualizado, sin capas extra.
- Si el sistema no tiene TeX, `tex.rs` instala TinyTeX (TeX Live reducido) en la carpeta de datos de rutex, sin
  permisos de administrador, y añade con `tlmgr` los paquetes que una compilación eche en falta.

## Arquitectura

```
rutex (un solo proceso)
├── Hilo principal GTK
│   ├── window/      una ventana por proyecto: menús, paneles, compilación, historial, móvil
│   ├── editor.rs    pestañas, autoguardado, marcas, avisos al pasar el ratón
│   ├── toolbar.rs   barra de formato · palette.rs paleta de comandos · tableedit.rs tablas
│   └── pdf.rs       visor (solo páginas visibles, render en hilo aparte, caché acotada)
├── tex.rs           instala TeX Live (TinyTeX) y sus paquetes si el sistema no lo tiene
├── update.rs        actualiza rutex desde las publicaciones de GitHub
├── compiler.rs      latexmk al dejar de escribir (~800 ms) o con Ctrl+S
│                    -interaction=nonstopmode -synctex=1 -outdir=<caché>/<proyecto>
├── index.rs         secciones, etiquetas, citas y notas de todo el proyecto
├── history.rs       versiones en un repositorio Git privado, fuera del proyecto
├── changes.rs       PDF con los cambios desde una versión (latexdiff)
├── phone.rs         página para el móvil en la red local, solo mientras se usa
├── platform.rs      todo lo que cambia entre Linux, macOS y Windows
└── theme.rs         paletas propias o la del tema de Omarchy
```

- **Una sola tabla de comandos** (`commands.rs`): nombre, icono, atajo y palabras de búsqueda. De ahí
  salen los menús, la paleta, la barra, los atajos y su ventana de ayuda, así que nunca se contradicen.
- **Si sigues escribiendo durante una compilación**, la siguiente espera a que acabe en vez de
  cortarla: matar `pdflatex` a medias deja los `.aux` corruptos.
- **Textos en inglés, con tabla de traducción** (`i18n.rs`). Una prueba falla si falta el español.

### Diseño de la interfaz

- Los menús se agrupan por lo que se quiere hacer y no pasan de unas pocas entradas por nivel. Todo lo
  demás se encuentra escribiendo en la paleta (Ctrl+K).
- Un solo color de acento, para lo que está activo y la acción principal.
- Iconos propios de una única familia ([Phosphor](https://phosphoricons.com)), sin depender de los del sistema.
- En ventanas estrechas nada se corta: lo que no cabe pasa a un menú o se esconde por orden de importancia.

### El móvil

No hay app que instalar ni servidor externo: rutex sirve una página en la red local mientras el diálogo
lo tenga activado. La dirección lleva una clave aleatoria, solo se responde a redes privadas y editar está
apagado por defecto. Es HTTP sin cifrar, así que es para la red de casa.

### Ciclo de vida y recursos

- **Nada en segundo plano**: no hay servidor ni demonio. Al cerrar la última ventana el
  proceso termina.
- **Los procesos de compilación no quedan huérfanos**: cada `latexmk` (y los `pdflatex`/`biber`
  que lance) va en su propio grupo de procesos. Al cancelar o salir se mata el grupo entero, y en
  Linux `PR_SET_PDEATHSIG` hace que el kernel mate `latexmk` si la app se cierra de golpe.
- **Instancia única** (GApplication por D-Bus): abrir rutex otra vez enfoca la ventana existente
  en vez de duplicar el proceso.
- **CPU en reposo ≈ 0**: todo funciona por eventos, sin sondeos.
- **Los auxiliares (.aux, .log, .synctex.gz…) van a `~/.cache/rutex/`**, no a la carpeta del
  proyecto: el proyecto queda limpio (como en Overleaf) y la siguiente compilación es incremental.
- **PDF**: solo se renderizan las páginas visibles (±1) al zoom actual, con un límite de
  memoria para la caché. Al recompilar se mantiene la posición de scroll.
- Compilación en modo release con LTO y `strip`.

### Integración con Omarchy

- Archivo `.desktop` + icono en `~/.local/share/applications` → aparece en el lanzador (Super+Espacio).
- Atajo opcional en `~/.config/hypr/bindings.conf`, con la convención de Omarchy:
  `bindd = SUPER SHIFT, L, LaTeX, exec, omarchy-launch-or-focus dev.fran.Rutex "uwsm-app -- rutex"`
- Sigue el tema de Omarchy en directo, tanto la interfaz como los colores del código.

## macOS y Windows

`packaging/` crea la `.app` (con su `.dmg`) y la carpeta de Windows, con las librerías dentro. GitHub Actions
compila, prueba y arranca los tres sistemas con cada cambio, en sus máquinas estándar, que son gratis para
repositorios públicos. No van firmadas (el certificado es de pago), y por eso el sistema avisa la primera vez.

## Actualizaciones

`update.rs` pide a la última publicación de GitHub un `updates.txt` de pocas líneas (versión y SHA-256 de cada archivo),
10 segundos después de abrir: ni servidor propio, ni cuentas, ni límite de peticiones. Descarga con `curl` y comprueba la
suma. Nunca cambia nada debajo de un rutex abierto:

- **Linux:** el AppImage es un solo archivo y se sustituye con un `rename`; el que está en marcha conserva el antiguo.
- **macOS:** la `.app` nueva se deja al lado y se intercambian al cerrar.
- **Windows:** al cerrar se lanza el instalador en silencio. Copia en una carpeta aparte y al final intercambia las
  carpetas: si se apaga el ordenador a medias, el rutex que había sigue funcionando.

Compilado desde el código, solo avisa. Si una versión no consigue ponerse en su sitio tres veces, también. Para probarlo sin
publicar nada, `RUTEX_UPDATES` apunta a otra dirección (así lo hacen las pruebas de GitHub Actions).

## Ideas pendientes

- Preámbulo precompilado también para el documento, e `\includeonly` automático del capítulo que se edita.
- Colaboración en tiempo real. Hoy se hace con Git (botón Sincronizar).

## Dependencias

Están en el [README](../README.md#requirements).
