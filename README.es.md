# Asistente PoE2

[English](README.md) · **Español**

Un asistente pequeño que te dice qué hacer mientras juegas Path of Exile 2, siguiendo la guía que a ti te guste. Sirve para cualquier clase y cualquier build, en español y en inglés.

## ⬇ [Descargar PoE2-Assistant.zip](https://github.com/Naxs0/poe2-assistant/releases/latest/download/PoE2-Assistant.zip)

Windows 10 u 11 (64 bits) · Gratis y completa · [Invítame un café](https://ko-fi.com/naxs0)

No uses el botón verde **Code**: ese baja solo el código, sin el programa (`PoE2 Assistant.exe`).

![El árbol de pasivas del juego con un aro dorado alrededor de Manos ágiles, el punto que sigue en la guía, y un aviso que dice: Ganaste un punto](docs/tree-es.jpg)

[![El árbol de pasivas entero, tres luces doradas y la pregunta: ¿Dónde los pongo? Tócala para ver el video](docs/video-es.jpg)](https://naxs0.github.io/poe2-assistant/es/)

**[Míralo en 30 segundos](https://naxs0.github.io/poe2-assistant/es/)**, con sonido. Es una animación, hecha con capturas reales del juego y con las marcas, los avisos y las voces del asistente.

## Qué hace

- **Árbol de pasivas.** Cuando ganas un punto, te dice dónde lo quiere tu guía. Abre el árbol, aprieta `Ctrl+Alt+W` y un aro dorado te marca el lugar exacto. También copia lo que hay que buscar: pégalo en el buscador del árbol con `Ctrl+V`.
- **Gemas.** Te dice qué habilidades y asistencias usar, en qué orden y qué te falta para cada una. Al tallar una gema, `Ctrl+Alt+E` te marca cuál elegir.
- **Objetos.** Copia un objeto en el juego con `Ctrl+C` y lo compara con lo que llevas puesto: daño, aguante y resistencias, calculados para tu build. Los únicos, las monedas y las esencias traen además un precio aproximado. Si es un objeto de misión, te dice a dónde llevarlo, qué hacer ahí con él y qué te dan.
- **Campaña.** En cada zona nueva te dice qué hacer, cómo se llama ese sitio en tu mapa, qué premio tiene y adónde ir después. También recuerda los premios permanentes que te saltaste, y te avisa cuando vuelves a esa zona.
- **Filtro de botín.** Crea un filtro de objetos para tu guía, con sonidos para lo que importa.
- **Voz.** Puede decirte todo con una voz natural, para que no quites los ojos de la pelea.

![Seis avisos del asistente: dónde va tu punto nuevo, qué gema tallar, a dónde llevar un objeto de misión, unos guantes mejores que los tuyos, qué hacer en la zona a la que acabas de entrar y un premio que dejaste atrás](docs/cards-es.png)

Solo aconseja: nunca juega por ti.

## Cómo empezar

1. [Descarga el zip](https://github.com/Naxs0/poe2-assistant/releases/latest/download/PoE2-Assistant.zip) y descomprímelo en una carpeta propia, por ejemplo `C:\Asistente PoE2`. No dentro de *Archivos de programa*: tiene que poder actualizarse sola.
2. Abre `PoE2 Assistant.exe`. Windows puede avisarte de que no conoce la aplicación, porque no tiene una firma de pago: elige **Más información → Ejecutar de todas formas**. (Si tu Windows 11 tiene encendido el *Control Inteligente de Aplicaciones*, puede bloquearla, y no deja permitir solo esta aplicación.)
3. La primera vez baja lo que más pesa: Path of Building y la voz (unos 110 MB en español, 160 MB en inglés). Es una sola vez.
4. **Carga tu guía.** Pega el enlace de una guía de [Maxroll](https://maxroll.gg/poe2/build-guides), un enlace o código de Path of Building de cualquier parte, o abre una build que hayas descargado (un archivo `.build`, como los de Mobalytics). El filtro de botín se crea en la misma ventana; después elígelo en las opciones del juego.
5. **Conecta tu cuenta**, para que vea lo que llevas puesto. Haz clic derecho en el icono del asistente, junto al reloj, y elige **Conectar mi cuenta...**. Se abre Path of Building: en *Import/Export Build*, aprieta *Authorize with Path of Exile*, inicia sesión en la página oficial y cierra Path of Building. El juego lo pide otra vez cada 7 días.
6. **Juega.** El asistente se enciende y se apaga con el juego. Para tenerlo siempre listo, activa **Iniciar con Windows** en su menú.

## Atajos

| Teclas | Para qué |
| --- | --- |
| `Ctrl+C` sobre un objeto | ¿Me sirve este objeto? Si es de misión, ¿a dónde va? |
| `Ctrl+Alt+Q` | ¿Qué hago ahora? |
| `Ctrl+Alt+W` | ¿Dónde pongo mi punto? |
| `Ctrl+Alt+E` | ¿Qué habilidades pongo? |
| `Ctrl+Alt+R` | ¿Cómo voy? |
| `Ctrl+Alt+A` | Ver los atajos |
| `Ctrl+Alt+S` | Repetir el último aviso |
| `Ctrl+Alt+D` | Callar o activar la voz |

En los teclados donde `AltGr+Q` escribe la @, la sigue escribiendo en cualquier otro programa; si también la necesitas en el chat del juego, cambia ese atajo.

Todos se pueden cambiar en el menú del icono. Ahí también eliges qué avisos quieres, la voz y su volumen, el idioma, y dónde salen los avisos y qué tan transparentes son.

## Conviene saber

- **El juego tiene que estar en español o en inglés.** El asistente sigue el idioma del juego.
- **¿No ves los avisos encima del juego?** En las opciones del juego, pon la pantalla en ventana a tamaño completo (*Windowed Fullscreen*).
- **Tamaño de la pantalla.** Está hecho para 1920×1080 o más. En pantallas más chicas puede no leer algún nombre mientras tallas gemas. Si en la tuya una marca sale corrida, [dime](https://github.com/Naxs0/poe2-assistant/issues/new/choose) tu resolución.
- **Dos modos.** *I'mFast*, hecho en Rust, es con el que empieza: más rápido y liviano. *Normal* es el original, hecho en Python, y contesta lo mismo; necesita [Python 3](https://www.python.org/downloads/) con `pip install numpy scipy pillow`. Se cambia de uno a otro en el menú.
- **Se actualiza sola** al abrirla, sin preguntar y sin molestar. Solo te avisa cuando hay algo grande y nuevo. Cada actualización va firmada y, si una versión no arranca, vuelve sola la anterior. Se puede apagar en el menú.
- **No es perfecta.** El daño y el aguante son estimaciones de Path of Building, y las guías no siempre están completas. Si te dice algo mal, [cuéntame](https://github.com/Naxs0/poe2-assistant/issues/new/choose) qué dijo y qué debía decir.
- **Tus guías y opciones no se pierden.** Queda una copia en tu usuario de Windows, en `%APPDATA%\PoE2 Assistant`: si bajas el asistente otra vez a otra carpeta, sigues donde estabas.
- **Para quitarla**, ciérrala y borra su carpeta y `%APPDATA%\PoE2 Assistant`. Si activaste *Iniciar con Windows*, apágalo antes.

## Qué lee y qué no hace

Lee:

- **tu personaje** (equipo, gemas y pasivas), con tu permiso y por el inicio de sesión oficial;
- **el registro del juego** (`Client.txt`), para saber en qué zona estás y tu nivel;
- **el texto que copias** mientras el juego está abierto: si es un objeto, te contesta; si no, lo ignora y no lo guarda;
- **una imagen del juego**, solo cuando aprietas `Ctrl+Alt+W` o `Ctrl+Alt+E`, para encontrar el lugar que tiene que marcar. Se mira en tu PC y no se guarda.

No aprieta teclas ni hace clic por ti, no lee la memoria del juego y no cambia sus archivos. Lo único que agrega es tu filtro de botín, en la carpeta que el juego tiene para los filtros.

No hay servidores míos ni estadísticas: a mí no me llega nada de ti. Se conecta con pathofexile.com por tu personaje, con la página de la guía que pegas (y con Maxroll, si tu guía no dice cómo subir de nivel), con GitHub por las actualizaciones y los precios, con Hugging Face por las voces y con poe2db.tw por los nombres oficiales de gemas y pasivas nuevas.

### Tu cuenta

Grinding Gear Games no está registrando aplicaciones nuevas por ahora, así que el asistente lee tu personaje por medio de [Path of Building Community](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2), que sí está registrada. Inicias sesión con ella y el asistente usa ese mismo permiso. Por eso la página de inicio de sesión dice «Path of Building».

- El asistente nunca ve tu contraseña.
- El permiso es el que pide siempre Path of Building: tu perfil, ligas, personajes y comercio. El asistente solo lo usa para leer tus personajes.
- Se guarda solo en tu PC: en `pob\Settings.xml`, que no debes compartir, y en la copia de tu usuario de Windows, donde va cifrado.
- Cada pedido dice que viene de este asistente, y respeta los límites que ponen los servidores del juego.

Si Grinding Gear Games o la gente de Path of Building prefieren que funcione de otra manera, lo cambio.

> This product isn't affiliated with or endorsed by Grinding Gear Games in any way.
> (Este producto no está afiliado a Grinding Gear Games ni cuenta con su respaldo de ninguna manera).

## Apóyala

Es gratis y no hay nada reservado para quien dona. Si te sirve, puedes [invitarme un café en Ko-fi](https://ko-fi.com/naxs0). ¡Gracias!

## Créditos y licencia

Hecha por **NAXSO**. Se apoya en el trabajo de muchos otros, sobre todo de Path of Building Community y de Piper: están todos en [CREDITS.md](CREDITS.md).

[GPL-3.0](LICENSE): puedes usarla, compartirla y cambiarla, siempre que mantengas el crédito y que lo que publiques siga abierto con la misma licencia.

<details>
<summary><b>Para programadores</b></summary>

<br>

| Carpeta | Qué hay |
| --- | --- |
| `app/` | El icono junto al reloj, las ventanas, los atajos y el actualizador (C#) |
| `imfast/` | El modo I'mFast (Rust) |
| `asistente/` | El modo Normal (Python) |
| `motor/` | El puente con Path of Building, que hace las cuentas (Lua). Lo usan los dos modos |
| `datos/` | Nombres, campaña y traducciones |
| `herramientas/` | Lo que crea y publica una versión, y lo que lee los precios una vez por hora para todos |

**Para compilarla** necesitas Windows y [Rust](https://rustup.rs):

1. `powershell -ExecutionPolicy Bypass -File app\compilar.ps1` crea la aplicación con el compilador que trae Windows.
2. `cargo build --release` dentro de `imfast`, y copia `imfast.exe` de `target\release` a `imfast\`.
3. Abre la aplicación. Path of Building y la voz se bajan solos.

Mientras cambias cosas, apaga **Actualizarse sola** en el menú, o la próxima versión reemplazará tus archivos.

**Para agregar un idioma a la aplicación**, traduce `datos/idiomas/en.json` en un archivo nuevo con el código de tu idioma. Lo que dejes sin traducir sale en español, el original.

</details>
