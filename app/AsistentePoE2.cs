// Aplicacion "Asistente PoE2": vive junto al reloj, abre el juego si hace falta y enciende el asistente mientras juegas.
// Se compila con app\compilar.ps1 (usa el compilador que ya trae Windows).
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

[assembly: AssemblyTitle("PoE2 Assistant")]
[assembly: AssemblyProduct("PoE2 Assistant")]
[assembly: AssemblyCompany("NAXSO")]

static class Programa
{
    [STAThread]
    static void Main()
    {
        string r = AppDomain.CurrentDomain.BaseDirectory;
        if (Respaldo.EnTemporales(r)) // en los dos idiomas: desde ahi no estan los textos
        {
            MessageBox.Show("Unzip PoE2-Assistant.zip into a folder of its own first, and open the app from there. If you open it from inside the zip, Windows deletes everything when you close it."
                + "\r\n\r\nPrimero descomprime PoE2-Assistant.zip en una carpeta propia, y abre la aplicación desde ahí. Si la abres desde dentro del zip, Windows borra todo al cerrarla.", "PoE2 Assistant");
            return;
        }
        bool tras = Array.IndexOf(Environment.GetCommandLineArgs(), Actualizador.TRAS) >= 0;
        bool recuperado = Respaldo.Traer(r);
        var opciones = new Opciones(r);
        opciones.Crear();
        Idioma.Poner(r, opciones.Dato("idioma", "auto"));
        Modo.Empezar(r, opciones);
        if (Array.IndexOf(Environment.GetCommandLineArgs(), "--guias") >= 0) // solo la ventana de guias
        {
            Application.EnableVisualStyles();
            Application.Run(new VentanaGuias(r, opciones.Dato("personaje", ""), delegate { }));
            return;
        }
        bool nuevo;
        using (var unico = new Mutex(true, "AsistentePoE2-app", out nuevo))
        {
            if (!nuevo && tras) try { nuevo = unico.WaitOne(15000); } catch (AbandonedMutexException) { nuevo = true; } // la version de antes se esta cerrando
            if (!nuevo) { MessageBox.Show(Idioma.T("El asistente ya está abierto: búscalo junto al reloj."), Idioma.T("Asistente PoE2")); return; }
            Application.EnableVisualStyles();
            var actualizador = new Actualizador(r);
            if (actualizador.Reparar()) return;
            if (actualizador.FaltaLoPesado && new VentanaPreparar(actualizador).ShowDialog() != DialogResult.OK) return;
            Application.Run(new App(actualizador, unico, recuperado));
        }
    }
}

// Los textos en el idioma del jugador. El original es el espanol escrito aqui; cada otro idioma es un archivo datos\idiomas\xx.json, el mismo que usa el asistente.
static class Idioma
{
    static Dictionary<string, string> tabla = new Dictionary<string, string>();
    public static string Actual = "es";

    static string Archivo(string raiz, string cual) { return Path.Combine(raiz, "datos", "idiomas", cual + ".json"); }
    static Dictionary<string, string> Leer(string ruta)
    {
        try { return new JavaScriptSerializer { MaxJsonLength = int.MaxValue }.Deserialize<Dictionary<string, string>>(File.ReadAllText(ruta)); }
        catch (Exception) { return null; }
    }

    // preferido: "es", "en"..., o "auto" para seguir al juego. Un idioma que no tenemos se ve en ingles.
    public static void Poner(string raiz, string preferido)
    {
        string c = preferido != "" && preferido != "auto" ? preferido : DelJuego();
        if (c != "es" && !File.Exists(Archivo(raiz, c))) c = "en";
        tabla = c == "es" ? new Dictionary<string, string>() : Leer(Archivo(raiz, c));
        if (tabla == null) { tabla = new Dictionary<string, string>(); c = "es"; }
        Actual = c;
    }

    static string DelJuego()
    {
        string r = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "My Games", "Path of Exile 2", "poe2_production_Config.ini");
        try
        {
            var m = System.Text.RegularExpressions.Regex.Match(File.ReadAllText(r), @"^language=(\w+)", System.Text.RegularExpressions.RegexOptions.Multiline);
            if (m.Success) return m.Groups[1].Value.StartsWith("es") ? "es" : m.Groups[1].Value;
        }
        catch (IOException) { } catch (UnauthorizedAccessException) { }
        return CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "es" ? "es" : "en"; // sin los ajustes del juego: el idioma de Windows
    }

    // "es", "Español", "en", "English"...: cada archivo dice como se llama su idioma en la linea "Español".
    public static string[] Lista(string raiz)
    {
        var l = new List<string> { "es", "Español" };
        string d = Path.Combine(raiz, "datos", "idiomas");
        if (Directory.Exists(d))
            foreach (string f in Directory.GetFiles(d, "*.json"))
            {
                var t = Leer(f);
                if (t != null && t.ContainsKey("Español")) { l.Add(Path.GetFileNameWithoutExtension(f)); l.Add(t["Español"]); }
            }
        return l.ToArray();
    }

    // Cada {} se llena con lo que sigue, en orden; la traduccion puede cambiar el orden con {0}, {1}.
    public static string T(string s, params object[] a)
    {
        string t;
        if (!tabla.TryGetValue(s, out t) || t == "") t = s;
        for (int i = 0; i < a.Length; i++)
        {
            string x = Convert.ToString(a[i]), n = "{" + i + "}";
            int p = t.IndexOf("{}");
            t = t.Contains(n) ? t.Replace(n, x) : p >= 0 ? t.Substring(0, p) + x + t.Substring(p + 2) : t;
        }
        return t;
    }
}

// config.json: lo que eligio el jugador. Mientras el asistente esta encendido lo escribe el, para no pisarse.
// Lo tuyo (guias, opciones, personaje y sesion) se usa desde la carpeta de la aplicacion, pero tambien se guarda aparte, en tu usuario de Windows: si la bajas
// otra vez y la descomprimes en otra carpeta, sigues donde estabas.
static class Respaldo
{
    const string GUIA = "datos\\guia.json", GUIAS = "datos\\guias", OPCIONES = "config.json", SESION = "pob\\Settings.xml";
    static readonly string[] Suyos = { OPCIONES, GUIA, "datos\\app.ini", "datos\\atajos.ini", "datos\\personaje.json", "datos\\personaje.xml", "datos\\personajes.json", SESION };
    static string Lugar { get { return Environment.GetEnvironmentVariable("POE2_RESPALDO") ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "PoE2 Assistant"); } }
    static string Alla(string f) { return Path.Combine(Lugar, f == SESION ? "sesion.dat" : f); }
    static IEnumerable<string> Guias(string raiz)
    {
        string d = Path.Combine(raiz, GUIAS);
        return Directory.Exists(d) ? Directory.GetFiles(d, "*.json").Select(f => Path.Combine(GUIAS, Path.GetFileName(f))) : new string[0];
    }

    // Abierta desde dentro del zip: Windows la pone en una carpeta que despues borra.
    public static bool EnTemporales(string raiz) { return Path.GetFullPath(raiz).StartsWith(Path.GetFullPath(Path.GetTempPath()), StringComparison.OrdinalIgnoreCase); }

    // En esta carpeta no hay guia y en la de antes si: trae lo que falte, sin pisar nada. -> si trajo algo
    public static bool Traer(string raiz)
    {
        try
        {
            if (File.Exists(Path.Combine(raiz, GUIA)) || !File.Exists(Alla(GUIA))) return false;
            foreach (string f in Suyos.Concat(Guias(Lugar)).Where(f => File.Exists(Alla(f))))
            {
                string aqui = Path.Combine(raiz, f);
                if (File.Exists(aqui) && !(f == OPCIONES && File.ReadAllText(aqui) == Opciones.INICIALES)) continue;
                byte[] b = File.ReadAllBytes(Alla(f));
                try { if (f == SESION) b = ProtectedData.Unprotect(b, null, DataProtectionScope.CurrentUser); } catch (CryptographicException) { continue; } // de otro PC: se conecta otra vez
                Poner(aqui, b, File.GetLastWriteTimeUtc(Alla(f)));
            }
            return true;
        }
        catch (IOException) { return false; }
        catch (UnauthorizedAccessException) { return false; }
    }
    // Guarda lo que cambio desde la ultima vez. La sesion va cifrada: solo la abre este usuario de Windows.
    public static void Guardar(string raiz)
    {
        try
        {
            if (!File.Exists(Path.Combine(raiz, GUIA))) return;
            var guias = Guias(raiz).ToList();
            foreach (string f in Suyos.Concat(guias))
            {
                string aqui = Path.Combine(raiz, f);
                var i = new FileInfo(aqui);
                if (!i.Exists || i.Length == 0 || File.Exists(Alla(f)) && File.GetLastWriteTimeUtc(Alla(f)) >= i.LastWriteTimeUtc) continue;
                byte[] b = File.ReadAllBytes(aqui);
                Poner(Alla(f), f == SESION ? ProtectedData.Protect(b, null, DataProtectionScope.CurrentUser) : b, i.LastWriteTimeUtc);
            }
            // las guias que borraste; no las de otra carpeta desde la que tambien la usas
            string de = Path.Combine(Lugar, "carpeta.txt");
            if (File.Exists(de) && File.ReadAllText(de) == raiz) foreach (string f in Guias(Lugar).Except(guias, StringComparer.OrdinalIgnoreCase).ToList()) File.Delete(Alla(f));
            else File.WriteAllText(de, raiz);
        }
        catch (IOException) { } // en uso, o sin espacio: la proxima vez
        catch (UnauthorizedAccessException) { }
    }
    static void Poner(string f, byte[] b, DateTime cuando)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(f));
        File.WriteAllBytes(f + ".nuevo", b);
        File.SetLastWriteTimeUtc(f + ".nuevo", cuando);
        if (File.Exists(f)) File.Replace(f + ".nuevo", f, null); else File.Move(f + ".nuevo", f);
    }
}

class Opciones
{
    public const string INICIALES = "{\"personaje\": \"\", \"modo\": \"imfast\", \"volumen\": 0.4, \"opacidad\": 0.75, \"posicion\": \"izquierda\"}";
    readonly string ruta;
    public Opciones(string raiz) { ruta = Path.Combine(raiz, "config.json"); }
    // La primera vez que se abre.
    public void Crear()
    {
        if (!File.Exists(ruta)) File.WriteAllText(ruta, INICIALES, new UTF8Encoding(false));
    }

    public Dictionary<string, object> Leer()
    {
        try { return new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(File.ReadAllText(ruta)) ?? new Dictionary<string, object>(); }
        catch (Exception) { return new Dictionary<string, object>(); }
    }
    // clave: "volumen", o "voces/es" para una opcion dentro de otra
    public string Dato(string clave, string defecto)
    {
        object v = Leer();
        foreach (string k in clave.Split('/'))
        {
            var d = v as Dictionary<string, object>;
            if (d == null || !d.TryGetValue(k, out v) || v == null) return defecto;
        }
        return v is string ? (string)v : v is bool ? ((bool)v ? "1" : "0") : v is Dictionary<string, object> ? defecto : Convert.ToDouble(v).ToString(CultureInfo.InvariantCulture);
    }
    public void Guardar(string clave, object valor)
    {
        if (!File.Exists(ruta)) return;
        var d = Leer();
        if (d.Count == 0) return; // no se pudo leer: mejor no tocarlo
        string[] k = clave.Split('/');
        var en = d;
        if (k.Length == 2)
        {
            object v;
            en = d.TryGetValue(k[0], out v) && v is Dictionary<string, object> ? (Dictionary<string, object>)v : new Dictionary<string, object>();
            d[k[0]] = en;
        }
        en[k[k.Length - 1]] = valor;
        File.WriteAllText(ruta, new JavaScriptSerializer().Serialize(d), new UTF8Encoding(false));
    }
}

class App : ApplicationContext
{
    const string JUEGO = "steam://rungameid/2694490";
    // Solo se sabe abrir el de Steam. Quien lo tenga de otro lado lo abre como siempre, y el asistente se enciende igual.
    static readonly bool DeSteam = Convert.ToString(Microsoft.Win32.Registry.GetValue(@"HKEY_CURRENT_USER\Software\Valve\Steam\Apps\2694490", "Installed", 0)) == "1";
    readonly string raiz = AppDomain.CurrentDomain.BaseDirectory;
    readonly NotifyIcon icono = new NotifyIcon();
    readonly System.Windows.Forms.Timer reloj = new System.Windows.Forms.Timer();
    MenuItem estado, prueba, ahora, marcas, abrirJuego, conWindows;
    string dicho = "Esperando el juego"; // el estado, en espanol
    bool rapido; // el modo que esta encendido
    readonly Opciones opciones;
    readonly Atajos atajos;
    readonly Toques toques;
    readonly IntPtr trabajo;
    Process asistente;
    StreamWriter registro;
    DateTime cerrado = DateTime.MinValue, arranque, version;
    int fallos;
    readonly Actualizador actualizador;
    readonly Mutex unico;
    DateTime abriendo = DateTime.MinValue, buscar; // hasta cuando esperar a la version nueva al abrirse; cuando volver a mirar
    bool solo; // actualizarse sin preguntar
    string bajandoVoz;

    string Propias { get { return Path.Combine(raiz, "datos", "app.ini"); } }
    string Acceso { get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Startup), "Asistente PoE2.lnk"); } }

    public App(Actualizador actualizador, Mutex unico, bool recuperado)
    {
        this.actualizador = actualizador; this.unico = unico;
        trabajo = Trabajo.Crear();
        Respaldo.Guardar(raiz); // apenas se abre: asi tambien se guarda la guia que ya tenia quien viene de una version anterior
        opciones = new Opciones(raiz);
        atajos = new Atajos(Path.Combine(raiz, "datos", "atajos.ini"), Orden);
        toques = new Toques(Orden);
        icono.Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Armar();
        icono.DoubleClick += delegate { Guias(); };
        icono.Visible = true;

        bool tras = Array.IndexOf(Environment.GetCommandLineArgs(), Actualizador.TRAS) >= 0, silencio = tras || Array.IndexOf(Environment.GetCommandLineArgs(), "--silencio") >= 0;
        if (!JuegoAbierto() && !silencio)
        {
            if (abrirJuego.Checked && DeSteam) { Globo(T("Abriendo Path of Exile 2. El asistente se enciende solo.")); Abrir(JUEGO); }
            else Globo(T("Listo. Me enciendo cuando abras Path of Exile 2."));
        }
        // Al abrirse, primero se actualiza: el asistente espera unos segundos a saber si hay una version nueva.
        buscar = DateTime.Now.AddHours(3);
        if (solo && !tras) { actualizador.Buscar(); abriendo = DateTime.Now.AddSeconds(20); }
        reloj.Interval = abriendo == DateTime.MinValue ? 3000 : 200;
        int vueltas = 0;
        reloj.Tick += delegate { Revisar(); if (vueltas++ % 20 == 1) { Respaldo.Guardar(raiz); Descansar(); } };
        reloj.Start();
        Revisar();
        if (recuperado) Globo(T("Encontré tus guías y tus opciones de antes: sigues donde estabas."));
        if (!tras) return;
        actualizador.AquiEstoy();
        string novedad = actualizador.Novedad(Idioma.Actual);
        if (novedad != "") Globo(novedad);
    }

    static string T(string s, params object[] a) { return Idioma.T(s, a); }

    // Devuelve a Windows la memoria que quedo de armar el menu; vuelve sola si hace falta.
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll")] static extern bool SetProcessWorkingSetSize(IntPtr h, IntPtr minimo, IntPtr maximo);
    static void Descansar() { SetProcessWorkingSetSize(GetCurrentProcess(), (IntPtr)(-1), (IntPtr)(-1)); }

    // El menu, en el idioma elegido. Al cambiar de idioma se arma otra vez.
    void Armar()
    {
        string propias = File.Exists(Propias) ? File.ReadAllText(Propias) : "";
        bool abrir = !propias.Contains("abrir_juego=0");
        solo = !propias.Contains("actualizar=0");
        estado = new MenuItem("") { Enabled = false };
        prueba = new MenuItem(T("Probar un aviso"), delegate { Orden("prueba"); });
        ahora = new MenuItem(T("Pedir un aviso"));
        foreach (string o in Atajos.Ordenes) { string orden = o; ahora.MenuItems.Add(new MenuItem("", delegate { Orden(orden); })); }
        ahora.MenuItems.Add(new MenuItem(T("¿Me sirve este objeto?") + "\tCtrl+C") { Enabled = false });
        var avisos = new MenuItem(T("Qué avisos quiero"), new[] {
            Aviso(T("Al subir de nivel"), "nivel"), Aviso(T("Al ganar puntos (libros)"), "puntos"), Aviso(T("Recordarme puntos sin usar"), "recordar"),
            Aviso(T("Gemas nuevas de la guía"), "gemas"), Aviso(T("Guía en cada zona nueva"), "zonas"), Aviso(T("Premios de campaña que me salté"), "premios", "tarjeta"),
            Aviso(T("Objetos que copio (Ctrl+C)"), "objetos"), Aviso(T("Resumen al empezar"), "inicio") });
        marcas = new MenuItem(T("Marcas doradas, al apretar el atajo"), new[] { Marca(T("Próximo punto, con el árbol abierto"), "arbol"), Marca(T("Qué gema elegir, al tallar"), "gemas") });
        Rotular();
        var volumen = Elegir(T("Volumen de la voz"), opciones.Dato("volumen", "0.4"), v => Ajustar("volumen " + v, "volumen", Numero(v)), "0", T("Sin voz, solo aviso"), "0.15", T("Muy bajo") + " (15%)", "0.25", T("Bajo") + " (25%)",
            "0.4", T("Medio") + " (40%)", "0.6", T("Alto") + " (60%)", "0.8", T("Muy alto") + " (80%)", "1", T("Máximo"));
        var voz = Elegir(T("Voz"), VozElegida(), ElegirVoz, Voces());
        var posicion = Elegir(T("Posición del aviso"), opciones.Dato("posicion", "izquierda"), v => Ajustar("posicion " + v, "posicion", v), "izquierda", T("Izquierda"), "centro", T("Arriba al centro"), "derecha", T("Derecha"));
        var opacidad = Elegir(T("Transparencia"), opciones.Dato("opacidad", "0.75"), v => Ajustar("opacidad " + v, "opacidad", Numero(v)), "0.55", T("Muy transparente"), "0.75", T("Normal"), "0.92", T("Casi sólido"));
        var lenguas = new List<string> { "auto", T("Automático, el del juego") };
        lenguas.AddRange(Idioma.Lista(raiz));
        var lengua = Elegir(Idioma.Actual == "en" ? "Language" : T("Idioma") + " / Language", opciones.Dato("idioma", "auto"), CambiarIdioma, lenguas.ToArray());
        var modo = Elegir(T("Modo"), Modo.Rapido ? "imfast" : "normal", CambiarModo, "normal", Modo.Nombre(false), "imfast", Modo.Nombre(true) + " (" + T("más rápido y liviano") + ")");
        for (int i = 0; i < 2; i++) modo.MenuItems[i].Enabled = Modo.Hay(i == 1);
        abrirJuego = new MenuItem(T("Abrir el juego junto con el asistente"), delegate { abrirJuego.Checked = !abrirJuego.Checked; Guardar(); }) { Checked = abrir, Visible = DeSteam };
        string mia = actualizador.Version;
        var sola = new MenuItem(mia == "" ? T("Actualizarse sola") : T("Actualizarse sola (versión {})", mia)) { Checked = solo, Enabled = mia != "" };
        sola.Click += delegate { sola.Checked = solo = !solo; Guardar(); };
        conWindows = new MenuItem(T("Iniciar con Windows (sin abrir el juego)"), delegate { ConWindows(!conWindows.Checked); }) { Checked = File.Exists(Acceso) };
        icono.ContextMenu = new ContextMenu(new[] { estado, new MenuItem("-"), new MenuItem(T("Mi guía y filtro..."), delegate { Guias(); }) { DefaultItem = true }, new MenuItem(T("Conectar mi cuenta..."), delegate { Conectar(); }), ahora, avisos, marcas, new MenuItem(T("Configurar atajos de teclado..."), delegate { ConfigurarAtajos(); }),
            new MenuItem("-"), modo, lengua, voz, volumen, posicion, opacidad, prueba, new MenuItem("-"),
            new MenuItem(T("Abrir Path of Exile 2"), delegate { Abrir(JUEGO); }) { Visible = DeSteam }, abrirJuego, conWindows, sola, new MenuItem("-"),
            new MenuItem(T("¿Algo mal o una idea? Cuéntame..."), delegate { Opinar(); }), new MenuItem(T("Salir"), delegate { Salir(); }) });
        Habilitar(Vivo());
        Estado(dicho);
    }

    // Un submenu donde se elige una sola cosa; la elegida lleva su marca. pares: valor, texto, valor, texto...
    void Opinar()
    {
        const string PAGINA = Actualizador.CASA + "/issues/new/choose";
        try { Process.Start(PAGINA); } catch (Exception) { Globo(T("No pude abrir el navegador. La página es {}", PAGINA)); }
    }

    MenuItem Elegir(string titulo, string actual, Action<string> alElegir, params string[] pares)
    {
        var m = new MenuItem(titulo);
        for (int i = 0; i < pares.Length; i += 2)
        {
            string valor = pares[i];
            var op = new MenuItem(pares[i + 1]) { RadioCheck = true, Checked = valor == actual };
            op.Click += delegate { foreach (MenuItem x in m.MenuItems) x.Checked = x == op; alElegir(valor); };
            m.MenuItems.Add(op);
        }
        return m;
    }

    // Las voces instaladas que hablan el idioma elegido (es_MX-claude-high.onnx), la de Windows, y las que se pueden bajar.
    string[] Voces()
    {
        var l = new List<string>();
        string d = Path.Combine(raiz, "voz", "voces");
        if (Directory.Exists(d))
            foreach (string f in Directory.GetFiles(d, Idioma.Actual + "_*.onnx")) { string n = Path.GetFileNameWithoutExtension(f); l.Add(n.Split('-')[1]); l.Add(NombreVoz(n)); }
        l.Add("windows"); l.Add("Windows");
        foreach (var v in actualizador.Voces)
            if (v.Key.StartsWith(Idioma.Actual + "_")) { l.Add("bajar " + v.Key); l.Add(T("{}: bajarla, {} MB", NombreVoz(v.Key), v.Value / 1048576)); }
        return l.ToArray();
    }
    static string NombreVoz(string archivo) // es_MX-claude-high -> Claude (México)
    {
        string[] p = archivo.Split('-');
        string pais = p[0].Substring(3);
        try { pais = new RegionInfo(pais).NativeName; } catch (ArgumentException) { }
        return char.ToUpper(p[1][0]) + p[1].Substring(1) + " (" + pais + ")";
    }
    void ElegirVoz(string v)
    {
        if (!v.StartsWith("bajar ")) { Ajustar("voz " + v, "voces/" + Idioma.Actual, v); return; }
        Armar(); // hasta que llegue sigue la de ahora
        if (actualizador.Ocupado) { Globo(T("Ya estoy bajando algo. Prueba en un momento.")); return; }
        bajandoVoz = v.Substring(6);
        actualizador.TraerVoz(bajandoVoz);
        Globo(T("Bajando la voz de {}. Te aviso cuando esté.", NombreVoz(bajandoVoz)));
    }
    void VozLista()
    {
        string v = bajandoVoz;
        bajandoVoz = null;
        if (actualizador.Error != null) { Globo(T("No pude bajar la voz: {}", actualizador.Error)); return; }
        Ajustar("voz " + v.Split('-')[1], "voces/" + v.Substring(0, 2), v.Split('-')[1]);
        Globo(T("Listo: ya habla {}.", NombreVoz(v)));
        Armar();
    }
    string VozElegida()
    {
        string v = opciones.Dato("voces/" + Idioma.Actual, Idioma.Actual == "es" ? opciones.Dato("voz", "claude") : "");
        string[] l = Voces();
        return Array.IndexOf(l, v) >= 0 ? v : l[0];
    }

    void CambiarIdioma(string cual)
    {
        Ajustar("idioma " + cual, "idioma", cual);
        Idioma.Poner(raiz, cual);
        if (guias != null) guias.Close(); // se abre otra vez, en el idioma nuevo
        Armar();
    }

    void CambiarModo(string cual)
    {
        bool vivo = Vivo();
        if (vivo)
        {
            Globo(T("Cambiando al modo {}: tarda unos segundos.", Modo.Nombre(cual == "imfast")));
            Apagar();
        }
        opciones.Guardar("modo", cual); // con el asistente ya cerrado, para no pisarse
        Modo.Elegido();
        fallos = 0;
        if (vivo) Revisar();
    }

    // El modo que estaba encendido no pudo: sigue el otro, si esta instalado.
    bool OtroModo()
    {
        if (!Modo.Fallo(rapido)) return false;
        Globo(T("El modo {} se cerró solo. Sigo en modo {}.", Modo.Nombre(rapido), Modo.Nombre(!rapido)));
        fallos = 0;
        Armar(); // el menu marca el que se usa de verdad
        return true;
    }

    VentanaGuias guias;
    // La cuenta se conecta en Path of Building: el guarda la sesion en Settings.xml y el asistente nota el cambio.
    void Conectar()
    {
        string pob = Path.Combine(raiz, "pob"), exe = Path.Combine(pob, "Path of Building-PoE2.exe");
        try
        {
            foreach (Process p in Process.GetProcessesByName(Path.GetFileNameWithoutExtension(exe)))
                if (Es(p, exe))
                {
                    SetForegroundWindow(p.MainWindowHandle);
                    Globo(T("Path of Building ya está abierto: toca «Import/Export Build» y luego «Authorize with Path of Exile»."));
                    return;
                }
            EnEsaPantalla(pob, T("Conectar mi cuenta"));
            Process.Start(new ProcessStartInfo(exe) { WorkingDirectory = pob, UseShellExecute = false }).Dispose();
            Globo(T("Se abre Path of Building: toca «Authorize with Path of Exile» y entra con tu cuenta en el navegador."));
        }
        catch (Exception e) { Globo(T("No pude abrir Path of Building: {}", e.Message)); }
    }
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr ventana);
    static bool Es(Process p, string exe)
    {
        try { return string.Equals(p.MainModule.FileName, exe, StringComparison.OrdinalIgnoreCase); } catch (Exception) { return false; }
    }
    // Path of Building se abre donde quedo la ultima vez. Se le anota que quedo en la pantalla del boton, para que no haya que buscarlo.
    static void EnEsaPantalla(string pob, string nombre)
    {
        const string RAIZ = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<PathOfBuilding2>\n\t{0}\n</PathOfBuilding2>\n";
        string build = Path.Combine(pob, "Builds", nombre + ".xml"), ajustes = Path.Combine(pob, "Settings.xml");
        string version = Regex.Match(File.ReadAllText(Path.Combine(pob, "GameVersions.lua")), "liveTargetVersion = \"(\\w+)\"").Groups[1].Value;
        string b = File.Exists(build) ? File.ReadAllText(build) : string.Format(RAIZ, "<Build viewMode=\"\" level=\"1\" targetVersion=\"" + version + "\"/>");
        Directory.CreateDirectory(Path.GetDirectoryName(build));
        File.WriteAllText(build, Regex.Replace(b, "viewMode=\"\\w*\"", "viewMode=\"IMPORT\""));
        string a = File.Exists(ajustes) ? File.ReadAllText(ajustes) : "";
        if (!a.Contains("</PathOfBuilding2>")) a = string.Format(RAIZ, "<Mode/>"); // no hay, o esta danado y no se puede leer
        string modo = "<Mode mode=\"BUILD\">\n\t\t<Arg string=\"Builds/" + nombre + ".xml\"/>\n\t\t<Arg string=\"" + nombre + "\"/>\n\t</Mode>";
        File.WriteAllText(ajustes, new Regex("<Mode\\b[^>]*(?<=/)>|<Mode\\b.*?</Mode>", RegexOptions.Singleline).Replace(a, delegate { return modo; }, 1)); // lo demas queda igual
    }

    void Guias()
    {
        if (guias != null) { guias.Activate(); return; }
        guias = new VentanaGuias(raiz, opciones.Dato("personaje", ""), delegate { if (asistente != null) Apagar(); });
        guias.FormClosed += delegate { guias = null; };
        guias.Show();
        guias.Activate();
    }

    bool configurando;
    void Rotular()
    {
        for (int i = 0; i < Atajos.Ordenes.Length; i++)
            ahora.MenuItems[i].Text = T(Atajos.Titulos[i]) + (atajos.Teclas[i].Vacia ? "" : "\t" + atajos.Teclas[i]);
        for (int i = 0; i < 2; i++) // el arbol va con "puntos" y el tallado con "gemas": los atajos 1 y 2
            marcas.MenuItems[i].Text = marcas.MenuItems[i].Text.Split('\t')[0] + (atajos.Teclas[i + 1].Vacia ? "" : "\t" + atajos.Teclas[i + 1]);
    }
    void ActivarAtajos()
    {
        string ocupados = atajos.Activar(true);
        if (ocupados != "") Globo(T("Otro programa ya usa:{}. Cámbialo en Configurar atajos.", ocupados));
    }
    void ConfigurarAtajos()
    {
        if (configurando) return;
        configurando = true;
        atajos.Activar(false); // para poder capturarlos en la ventana
        using (var v = new VentanaAtajos(atajos.Teclas))
            if (v.ShowDialog() == DialogResult.OK)
            {
                v.Resultado.CopyTo(atajos.Teclas, 0);
                atajos.Guardar();
                Rotular();
            }
        configurando = false;
        if (Vivo()) ActivarAtajos();
    }

    // Cada aviso puede ir con voz y tarjeta, solo tarjeta, o apagado.
    MenuItem Aviso(string titulo, string clave, string defecto = "todo")
    {
        return Elegir(titulo, opciones.Dato("aviso_" + clave, defecto), v => Ajustar("aviso " + clave + " " + v, "aviso_" + clave, v), "todo", T("Voz y tarjeta"), "tarjeta", T("Solo tarjeta, sin voz"), "nada", T("Apagado"));
    }

    // El asistente mira la pantalla una vez por cada pulsacion de su atajo. Con la marca apagada, ni eso.
    MenuItem Marca(string titulo, string clave)
    {
        var m = new MenuItem(titulo) { Checked = opciones.Dato("marca_" + clave, "1") == "1" };
        m.Click += delegate { m.Checked = !m.Checked; Ajustar("marca " + clave + " " + (m.Checked ? "1" : "0"), "marca_" + clave, m.Checked); };
        return m;
    }

    static double Numero(string v) { return double.Parse(v, CultureInfo.InvariantCulture); }
    // Una opcion: si el asistente esta encendido la cambia y la guarda el; si no, queda guardada para cuando se encienda.
    void Ajustar(string orden, string clave, object valor) { if (Vivo()) Orden(orden); else opciones.Guardar(clave, valor); }
    void Habilitar(bool si) { ahora.Enabled = prueba.Enabled = si; }
    void Globo(string t) { icono.ShowBalloonTip(4000, T("Asistente PoE2"), t, ToolTipIcon.None); }
    bool Vivo() { return asistente != null && !asistente.HasExited; }
    void Estado(string t)
    {
        dicho = t;
        string cual = rapido && Vivo() ? " (" + Modo.Nombre(true) + ")" : "";
        estado.Text = T(t) + cual;
        icono.Text = T("Asistente PoE2") + ": " + T(t).ToLower() + cual;
    }

    static string registroJuego; // logs\Client.txt, junto al juego abierto
    static bool JuegoAbierto()
    {
        bool hay = false;
        foreach (var p in Process.GetProcesses())
            using (p) if (p.ProcessName.StartsWith("PathOfExile", StringComparison.OrdinalIgnoreCase))
                {
                    hay = true;
                    if (registroJuego == null)
                        try
                        {
                            string l = Path.Combine(Path.GetDirectoryName(p.MainModule.FileName), "logs", "Client.txt");
                            if (File.Exists(l)) registroJuego = l;
                        }
                        catch (System.ComponentModel.Win32Exception) { } catch (InvalidOperationException) { }
                }
        return hay;
    }

    void Abrir(string que)
    {
        try { Process.Start(que); } catch (Exception e) { Globo(T("No pude abrir el juego: {}", e.Message)); }
    }

    // Pone la version nueva: solo al abrirse la aplicacion, o con el juego cerrado y sin ventanas abiertas. -> si hay que dejar todo lo demas
    bool Actualizarse()
    {
        if (bajandoVoz != null && !actualizador.Ocupado) VozLista();
        if (actualizador.Lista && solo && asistente == null && guias == null && !configurando && (abriendo != DateTime.MinValue || !JuegoAbierto()))
        {
            reloj.Stop();
            icono.Visible = false;
            atajos.Activar(false);
            if (actualizador.Poner(unico)) { ExitThread(); return true; }
            icono.Visible = true; // no se pudo: sigue la de siempre
            reloj.Start();
        }
        if (abriendo != DateTime.MinValue)
        {
            if (actualizador.Ocupado && DateTime.Now < abriendo) return true;
            abriendo = DateTime.MinValue;
            reloj.Interval = 3000;
        }
        if (DateTime.Now > buscar && solo) { buscar = DateTime.Now.AddHours(3); actualizador.Buscar(); }
        return false;
    }

    void Revisar()
    {
        if (Actualizarse()) return;
        atajos.Poner(); // por si cambiaste de teclado
        if (JuegoAbierto())
        {
            cerrado = DateTime.MinValue;
            if (Vivo())
            {
                if ((DateTime.Now - arranque).TotalMinutes > 2) { fallos = 0; actualizador.Confirmar(); }
                DateTime v = Version();
                if (v <= version || (DateTime.Now - v).TotalSeconds < 10) return; // espera a que se termine de guardar
                Apagar(); // hay una version nueva del asistente: se cambia sola, sin cerrar la aplicacion
            }
            if (asistente != null) { Apagar(); fallos++; }
            if (fallos >= 2 && actualizador.Retroceder()) { Salir(); return; } // es la version nueva la que falla
            if (fallos >= 2) OtroModo();
            if (fallos >= 3) { if (fallos == 3) { fallos++; Estado("Con errores"); Globo(T("El asistente se cerró varias veces. Mira datos\\asistente.log")); } return; }
            Encender();
        }
        else if (asistente != null)
        {
            if (cerrado == DateTime.MinValue) cerrado = DateTime.Now;
            else if ((DateTime.Now - cerrado).TotalSeconds > 30) { Apagar(); fallos = 0; Estado("Esperando el juego"); }
        }
        else fallos = 0;
    }

    bool pedida;
    void Encender()
    {
        if (!File.Exists(Path.Combine(raiz, "datos", "guia.json")))
        {
            Estado("Falta elegir una guía");
            if (!pedida) { pedida = true; Guias(); }
            return;
        }
        string antes = Idioma.Actual;
        Idioma.Poner(raiz, opciones.Dato("idioma", "auto")); // puede que hayas cambiado el idioma del juego
        if (Idioma.Actual != antes) Armar();
        rapido = Modo.Rapido;
        var i = Modo.Preparar(rapido, false, toques.Sirve ? "--app --toques" : "--app");
        if (registroJuego != null) i.EnvironmentVariables["POE2_REGISTRO"] = registroJuego;
        try
        {
            string log = Path.Combine(raiz, "datos", "asistente.log");
            if (File.Exists(log)) File.Copy(log, Path.Combine(raiz, "datos", "asistente-anterior.log"), true); // por si se cerro solo
            registro = new StreamWriter(log, false, new UTF8Encoding(false)) { AutoFlush = true };
            var r = registro;
            DataReceivedEventHandler anotar = (s, e) =>
            {
                if (e.Data == null) return;
                if (e.Data.StartsWith("@@toques ")) { toques.Escuchar(e.Data.EndsWith("1")); return; } // hay marcas puestas, o ya no
                lock (r) { try { r.WriteLine(e.Data == "" ? "" : DateTime.Now.ToString("HH:mm:ss") + e.Data); } catch (ObjectDisposedException) { } }
            };
            asistente = new Process { StartInfo = i };
            asistente.OutputDataReceived += anotar;
            asistente.ErrorDataReceived += anotar;
            asistente.Start();
            Trabajo.Asignar(trabajo, asistente.Handle); // si la aplicacion se cierra, se cierra todo con ella
            asistente.BeginOutputReadLine();
            asistente.BeginErrorReadLine();
            arranque = DateTime.Now;
            version = Version();
            Estado("Activo");
            Habilitar(true);
            if (!configurando) ActivarAtajos();
        }
        catch (Exception e)
        {
            asistente = null;
            if (registro != null) registro.Dispose();
            fallos++;
            if (OtroModo()) Encender();
            else Globo(T("No pude encender el asistente: {}", e.Message));
        }
    }

    // La fecha del archivo mas nuevo del asistente, en el modo encendido, y del motor.
    DateTime Version()
    {
        var v = DateTime.MinValue;
        try
        {
            var archivos = new List<string>();
            foreach (string d in new[] { rapido ? "imfast" : "asistente", "motor" }) archivos.AddRange(Directory.GetFiles(Path.Combine(raiz, d)));
            foreach (string f in archivos)
                if (f.EndsWith(".py") || f.EndsWith(".lua") || f.EndsWith(".ps1") || f.EndsWith(".exe"))
                {
                    var t = File.GetLastWriteTime(f);
                    if (t > v) v = t;
                }
        }
        catch (IOException) { }
        return v;
    }

    void Orden(string t)
    {
        if (!Vivo()) return;
        try { asistente.StandardInput.WriteLine(t); asistente.StandardInput.Flush(); } catch (IOException) { }
    }

    void Apagar()
    {
        atajos.Activar(false);
        toques.Escuchar(false);
        Orden("salir");
        try { if (!asistente.WaitForExit(4000)) asistente.Kill(); } catch (InvalidOperationException) { } catch (System.ComponentModel.Win32Exception) { }
        asistente.Dispose();
        asistente = null;
        if (registro != null) lock (registro) registro.Dispose();
        Habilitar(false);
    }

    void Guardar() { File.WriteAllText(Propias, "abrir_juego=" + (abrirJuego.Checked ? "1" : "0") + "\r\nactualizar=" + (solo ? "1" : "0")); }

    void ConWindows(bool si)
    {
        try
        {
            if (si)
            {
                dynamic w = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
                dynamic a = w.CreateShortcut(Acceso);
                a.TargetPath = Application.ExecutablePath;
                a.Arguments = "--silencio";
                a.WorkingDirectory = raiz;
                a.Save();
            }
            else File.Delete(Acceso);
            conWindows.Checked = File.Exists(Acceso);
        }
        catch (Exception e) { Globo(T("No pude cambiarlo: {}", e.Message)); }
    }

    void Salir()
    {
        reloj.Stop();
        icono.Visible = false;
        atajos.Dispose();
        if (asistente != null) Apagar();
        Respaldo.Guardar(raiz);
        ExitThread();
    }
}

// Una combinacion de teclas, escrita como "Ctrl+Alt+W".
class Tecla
{
    public uint Mod; public Keys Cual;
    public bool Vacia { get { return Cual == Keys.None; } }
    static readonly Keys[] Raras = { Keys.Oem5, Keys.Oem4, Keys.Oem6, Keys.Oem1, Keys.Oem7, Keys.Oemplus, Keys.Oem2, Keys.Oemcomma, Keys.OemPeriod, Keys.OemMinus, Keys.Oem3, Keys.Oem102 };
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint c, uint t);

    public static Tecla De(Keys datos)
    {
        var t = new Tecla { Cual = datos & Keys.KeyCode };
        if ((datos & Keys.Alt) != 0) t.Mod |= 1;
        if ((datos & Keys.Control) != 0) t.Mod |= 2;
        if ((datos & Keys.Shift) != 0) t.Mod |= 4;
        return t;
    }
    public static Tecla Leer(string s)
    {
        var t = new Tecla();
        foreach (string p in (s ?? "").Split('+'))
        {
            string x = p.Trim();
            if (x == "Ctrl") t.Mod |= 2;
            else if (x == "Alt") t.Mod |= 1;
            else if (x == "Shift") t.Mod |= 4;
            else if (x.Length == 1 && char.IsDigit(x[0])) t.Cual = Keys.D0 + (x[0] - '0');
            else if (x.StartsWith("Num") && x.Length == 4 && char.IsDigit(x[3])) t.Cual = Keys.NumPad0 + (x[3] - '0');
            else
            {
                Keys k;
                if (x != "" && Enum.TryParse(x, out k)) t.Cual = k;
                else foreach (var r in Raras) if (Nombre(r) == x) t.Cual = r;
            }
        }
        return t;
    }
    static string Nombre(Keys k)
    {
        if (k >= Keys.D0 && k <= Keys.D9) return ((int)(k - Keys.D0)).ToString();
        if (k >= Keys.NumPad0 && k <= Keys.NumPad9) return "Num" + (int)(k - Keys.NumPad0);
        if (Array.IndexOf(Raras, k) >= 0) { uint c = MapVirtualKey((uint)k, 2) & 0xFFFF; if (c > 32 && c != '+') return ((char)c).ToString(); }
        return k.ToString();
    }
    public override string ToString()
    {
        if (Vacia) return "";
        return ((Mod & 2) != 0 ? "Ctrl+" : "") + ((Mod & 1) != 0 ? "Alt+" : "") + ((Mod & 4) != 0 ? "Shift+" : "") + Nombre(Cual);
    }
    // Por que no se puede usar, o null si esta bien.
    public string Problema()
    {
        bool f = Cual >= Keys.F1 && Cual <= Keys.F24;
        if ((Mod & 3) == 0 && !f) return Idioma.T("Agrega Ctrl o Alt: sola, esa tecla te haría falta para jugar o escribir.");
        string t = ToString();
        if (t == "Alt+F4") return Idioma.T("Alt+F4 cierra el juego.");
        if (t == "Ctrl+C") return Idioma.T("Ctrl+C ya se usa para copiar objetos.");
        if (t == "Ctrl+V" || t == "Ctrl+X" || t == "Ctrl+Z" || t == "Ctrl+A") return Idioma.T("{} se usa en todos los programas.", t);
        if (t == "Alt+Tab" || t == "Ctrl+Alt+Delete" || t == "Alt+Escape" || t == "Ctrl+Escape") return Idioma.T("{} es de Windows.", t);
        return null;
    }
}

// Atajos globales, solo mientras el juego esta abierto.
// Windows avisa cuando los pulsas; no se lee el teclado ni se envian teclas a ningun programa.
class Atajos : NativeWindow, IDisposable
{
    delegate void Cambio(IntPtr gancho, uint que, IntPtr ventana, int objeto, int hijo, uint hilo, uint cuando);
    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr h, int id, uint mod, uint tecla);
    [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr h, int id);
    [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint desde, uint hasta, IntPtr modulo, Cambio f, uint proceso, uint hilo, uint modo);
    [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr gancho);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder t, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr proceso);
    [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint hilo);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ToUnicodeEx(uint tecla, uint codigo, byte[] estado, StringBuilder t, int n, uint modo, IntPtr teclado);
    public static readonly string[] Ordenes = { "ahora", "puntos", "gemas", "resumen", "ayuda", "repetir", "silencio" };
    public static readonly string[] Titulos = { "¿Qué hago ahora?", "¿Dónde pongo mi punto?", "¿Qué habilidades pongo?", "¿Cómo voy?", "Ver todos los atajos", "Repetir el último aviso", "Callar o activar la voz" };
    public static readonly string[] Letras = { "Ctrl+Alt+Q", "Ctrl+Alt+W", "Ctrl+Alt+E", "Ctrl+Alt+R", "Ctrl+Alt+A", "Ctrl+Alt+S", "Ctrl+Alt+D" };
    public static readonly string[] Numeros = { "Ctrl+Alt+1", "Ctrl+Alt+2", "Ctrl+Alt+3", "Ctrl+Alt+4", "Ctrl+Alt+5", "Ctrl+Alt+6", "Ctrl+Alt+7" };
    public static readonly string[] Funcion = { "Shift+F1", "Shift+F2", "Shift+F3", "Shift+F4", "Shift+F5", "Shift+F6", "Shift+F7" };
    public readonly Tecla[] Teclas = new Tecla[7];
    readonly Action<string> accion;
    readonly string ruta;
    readonly bool[] puestos = new bool[7];
    readonly Cambio alCambiar; // guardado aqui, para que .NET no lo borre mientras Windows lo usa
    readonly IntPtr gancho;
    bool activos;

    public Atajos(string ruta, Action<string> a)
    {
        this.ruta = ruta; accion = a;
        CreateHandle(new CreateParams());
        alCambiar = delegate { Poner(); };
        gancho = SetWinEventHook(3, 3, IntPtr.Zero, alCambiar, 0, 0, 0); // cada vez que otra ventana pasa adelante
        for (int i = 0; i < 7; i++) Teclas[i] = Tecla.Leer(Letras[i]);
        if (File.Exists(ruta))
            foreach (string l in File.ReadAllLines(ruta, Encoding.UTF8))
            {
                int p = l.IndexOf('='), n = p > 0 ? Array.IndexOf(Ordenes, l.Substring(0, p)) : -1;
                if (n >= 0) Teclas[n] = Tecla.Leer(l.Substring(p + 1));
            }
        Guardar();
    }
    public void Guardar()
    {
        var l = new string[7];
        for (int i = 0; i < 7; i++) l[i] = Ordenes[i] + "=" + Teclas[i];
        File.WriteAllLines(ruta, l, new UTF8Encoding(false));
    }
    public string Activar(bool si)
    {
        activos = si;
        return Poner();
    }
    // Para Windows, AltGr es lo mismo que Ctrl+Alt, y en muchos teclados AltGr+Q escribe la arroba. Fuera del juego, los atajos que escriben algo se sueltan.
    public string Poner()
    {
        IntPtr delante = GetForegroundWindow(); // la de ahora: Windows tambien avisa de ventanas que no llegan a quedar adelante
        var nombre = new StringBuilder(64);
        GetWindowText(delante, nombre, 64);
        bool juego = nombre.ToString() == "Path of Exile 2";
        IntPtr teclado = GetKeyboardLayout(GetWindowThreadProcessId(delante, IntPtr.Zero));
        string ocupados = "";
        for (int i = 0; i < 7; i++)
        {
            bool debe = activos && !Teclas[i].Vacia && (juego || !Escribe(Teclas[i], teclado));
            if (debe == puestos[i]) continue;
            if (!debe) UnregisterHotKey(Handle, i + 1);
            else if (!RegisterHotKey(Handle, i + 1, 0x4000 | Teclas[i].Mod, (uint)Teclas[i].Cual)) { ocupados += " " + Teclas[i]; continue; }
            puestos[i] = debe;
        }
        return ocupados;
    }
    static bool Escribe(Tecla t, IntPtr teclado)
    {
        if ((t.Mod & 3) != 3) return false;
        var estado = new byte[256];
        estado[0x11] = estado[0x12] = 0x80;
        if ((t.Mod & 4) != 0) estado[0x10] = 0x80;
        var letra = new StringBuilder(8);
        int n = ToUnicodeEx((uint)t.Cual, 0, estado, letra, 8, 4, teclado); // 4: solo pregunta, no escribe nada
        return n < 0 || n > 0 && letra.Length > 0 && letra[0] > 32;
    }
    protected override void WndProc(ref Message m)
    {
        int n = (int)m.WParam.ToInt64();
        if (m.Msg == 0x312 && n >= 1 && n <= 7) accion(Ordenes[n - 1]);
        base.WndProc(ref m);
    }
    public void Dispose() { UnhookWinEvent(gancho); Activar(false); DestroyHandle(); }
}

// Avisa cuando tocas algo (clic, arrastre, rueda o tecla), para quitar a tiempo las marcas doradas sin volver a mirar la pantalla.
// Escucha solo mientras hay una marca puesta, y solo dice que hubo un toque: no guarda ni envia que tecla fue.
class Toques : NativeWindow
{
    [StructLayout(LayoutKind.Sequential)] struct Aparato { public ushort Pagina, Uso; public uint Modo; public IntPtr Ventana; }
    [StructLayout(LayoutKind.Sequential)] struct Cabeza { public uint Tipo, Largo; public IntPtr De, W; }
    [DllImport("user32.dll")] static extern bool RegisterRawInputDevices(Aparato[] a, uint n, uint largo);
    [DllImport("user32.dll")] static extern uint GetRawInputData(IntPtr h, uint que, byte[] datos, ref uint largo, uint cabeza);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int t);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, int m, IntPtr w, IntPtr l);
    const int CAMBIAR = 0x8001, ENTRADA = 0xFF;
    static readonly uint LargoCabeza = (uint)Marshal.SizeOf(typeof(Cabeza));
    readonly Action<string> avisar;
    readonly bool[] apretada = new bool[256];
    Point desde;
    bool boton;
    public readonly bool Sirve;

    public Toques(Action<string> a)
    {
        avisar = a;
        CreateHandle(new CreateParams());
        Sirve = Registrar(true) && Registrar(false);
    }
    public void Escuchar(bool si) { PostMessage(Handle, CAMBIAR, (IntPtr)(si ? 1 : 0), IntPtr.Zero); } // se puede llamar desde cualquier hilo

    bool Registrar(bool si)
    {
        boton = false;
        for (int i = 8; i < 256; i++) apretada[i] = si && GetAsyncKeyState(i) < 0; // las del propio atajo, que aun no sueltas
        var a = new Aparato[2];
        for (int i = 0; i < 2; i++) a[i] = new Aparato { Pagina = 1, Uso = (ushort)(i == 0 ? 2 : 6), Modo = si ? 0x100u : 1u, Ventana = si ? Handle : IntPtr.Zero }; // raton y teclado
        return RegisterRawInputDevices(a, 2, (uint)Marshal.SizeOf(typeof(Aparato)));
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == CAMBIAR) Registrar(m.WParam != IntPtr.Zero);
        else if (m.Msg == ENTRADA) Leer(m.LParam);
        base.WndProc(ref m);
    }

    void Leer(IntPtr h)
    {
        uint largo = 0;
        GetRawInputData(h, 0x10000003, null, ref largo, LargoCabeza);
        if (largo < LargoCabeza + 16 || largo > 512) return;
        var d = new byte[largo];
        if (GetRawInputData(h, 0x10000003, d, ref largo, LargoCabeza) == uint.MaxValue) return;
        int p = (int)LargoCabeza;
        if (BitConverter.ToUInt32(d, 0) == 1)
        {
            int t = BitConverter.ToUInt16(d, p + 6) & 255;
            bool suelta = (BitConverter.ToUInt16(d, p + 2) & 1) != 0, ya = apretada[t];
            apretada[t] = !suelta;
            bool modificador = t >= 0x10 && t <= 0x12 || t >= 0xA0 && t <= 0xA5 || t == 0x5B || t == 0x5C || t == 255;
            bool atajo = GetAsyncKeyState(0x11) < 0 && GetAsyncKeyState(0x12) < 0; // Ctrl+Alt+algo: es para el asistente
            if (!suelta && !ya && !modificador && !atajo) avisar("toque tecla");
            return;
        }
        int b = BitConverter.ToUInt16(d, p + 4);
        if ((b & 0x0C00) != 0) avisar("toque rueda");
        if ((b & 0x0154) != 0) avisar("toque otro");
        if ((b & 1) != 0) { boton = true; desde = Cursor.Position; }
        if (!boton) return;
        Point a = Cursor.Position;
        if (Math.Abs(a.X - desde.X) + Math.Abs(a.Y - desde.Y) > 8) { boton = false; avisar("toque arrastre"); }
        else if ((b & 2) != 0) { boton = false; avisar("toque clic"); }
    }
}

// Casilla que captura la combinacion que pulses.
class Captura : TextBox
{
    public Tecla Valor = new Tecla();
    public event Action<Captura> Cambio;
    public Captura() { ReadOnly = true; TextAlign = HorizontalAlignment.Center; Cursor = Cursors.Hand; ShortcutsEnabled = false; }
    public void Poner(Tecla t) { Valor = t; Text = t.Vacia ? Idioma.T("(sin atajo)") : t.ToString(); }
    protected override void OnEnter(EventArgs e) { BackColor = Color.FromArgb(28, 64, 76); base.OnEnter(e); }
    protected override void OnLeave(EventArgs e) { BackColor = Color.FromArgb(13, 32, 39); base.OnLeave(e); }
    protected override bool ProcessCmdKey(ref Message m, Keys k)
    {
        Keys c = k & Keys.KeyCode;
        if (k == Keys.Tab || k == (Keys.Shift | Keys.Tab) || k == Keys.Escape || k == Keys.Enter) return base.ProcessCmdKey(ref m, k);
        if (c == Keys.ControlKey || c == Keys.Menu || c == Keys.ShiftKey || c == Keys.LWin || c == Keys.RWin) return true;
        Poner(k == Keys.Back || k == Keys.Delete ? new Tecla() : Tecla.De(k));
        if (Cambio != null) Cambio(this);
        return true;
    }
}

class VentanaAtajos : Form
{
    readonly Captura[] casillas = new Captura[7];
    readonly Label aviso = new Label();
    readonly Button guardar;
    static string T(string s, params object[] a) { return Idioma.T(s, a); }
    public Tecla[] Resultado { get { var r = new Tecla[7]; for (int i = 0; i < 7; i++) r[i] = casillas[i].Valor; return r; } }

    public VentanaAtajos(Tecla[] actuales)
    {
        Text = T("Atajos del Asistente PoE2");
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        AutoScaleDimensions = new SizeF(96, 96); AutoScaleMode = AutoScaleMode.Dpi;
        Font = new Font("Segoe UI", 11f);
        BackColor = Color.FromArgb(20, 48, 58); ForeColor = Color.FromArgb(234, 244, 243);
        FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen; TopMost = true; ClientSize = new Size(500, 560);
        Controls.Add(new Label { Text = T("Toca una casilla y pulsa las teclas que quieras.") + "\n" + T("Retroceso la deja sin atajo."), Location = new Point(22, 16), Size = new Size(456, 48) });
        for (int i = 0; i < 7; i++)
        {
            int y = 76 + i * 42;
            Controls.Add(new Label { Text = T(Atajos.Titulos[i]), Location = new Point(22, y + 3), Size = new Size(240, 28) });
            casillas[i] = new Captura { Location = new Point(270, y), Size = new Size(208, 30), BackColor = Color.FromArgb(13, 32, 39), ForeColor = Color.FromArgb(139, 228, 245), BorderStyle = BorderStyle.FixedSingle, AccessibleName = T(Atajos.Titulos[i]) };
            casillas[i].Poner(actuales[i]);
            casillas[i].Cambio += delegate { Validar(); };
            Controls.Add(casillas[i]);
        }
        Controls.Add(new Label { Text = T("O usa un grupo completo:"), Location = new Point(22, 380), Size = new Size(400, 26) });
        Grupo(T("Ctrl+Alt+letras"), Atajos.Letras, 22); Grupo(T("Ctrl+Alt+números"), Atajos.Numeros, 176); Grupo(T("Shift+F1 a F7"), Atajos.Funcion, 330);
        aviso.Location = new Point(22, 454); aviso.Size = new Size(456, 46); aviso.ForeColor = Color.FromArgb(255, 155, 115);
        Controls.Add(aviso);
        guardar = Boton(T("Guardar"), new Point(250, 508), new Size(110, 36), true);
        guardar.DialogResult = DialogResult.OK;
        var cancelar = Boton(T("Cancelar"), new Point(368, 508), new Size(110, 36), false);
        cancelar.DialogResult = DialogResult.Cancel;
        AcceptButton = guardar; CancelButton = cancelar;
        Validar();
    }
    Button Boton(string t, Point p, Size z, bool fuerte)
    {
        var b = new Button { Text = t, Location = p, Size = z, FlatStyle = FlatStyle.Flat, BackColor = fuerte ? Color.FromArgb(139, 228, 245) : Color.FromArgb(28, 64, 76), ForeColor = fuerte ? Color.FromArgb(6, 38, 46) : ForeColor };
        b.FlatAppearance.BorderSize = 0;
        Controls.Add(b);
        return b;
    }
    void Grupo(string t, string[] teclas, int x)
    {
        var b = Boton(t, new Point(x, 410), new Size(148, 34), false);
        b.Font = new Font("Segoe UI", 9.5f);
        b.Click += delegate { for (int i = 0; i < 7; i++) casillas[i].Poner(Tecla.Leer(teclas[i])); Validar(); };
    }
    void Validar()
    {
        string mal = "";
        for (int i = 0; i < 7 && mal == ""; i++)
        {
            if (casillas[i].Valor.Vacia) continue;
            mal = casillas[i].Valor.Problema() ?? "";
            for (int j = 0; j < i && mal == ""; j++)
                if (casillas[j].Valor.ToString() == casillas[i].Valor.ToString()) mal = T("{} está repetido.", casillas[i].Valor);
        }
        aviso.Text = mal;
        guardar.Enabled = mal == "";
    }
}

class VentanaGuias : Form
{
    static readonly string[,] Paginas = {
        { "Maxroll", "https://maxroll.gg/poe2/build-guides", "La más fácil: abre una guía, copia el enlace de arriba y pégalo aquí." },
        { "pobb.in", "https://pobb.in/", "Para enlaces que te pase un amigo o un creador. Copia el enlace y pégalo aquí." },
        { "Mobalytics", "https://mobalytics.gg/poe-2/builds", "No deja leer sus páginas. Descarga la build y ábrela aquí con «Abrir archivo», o copia su código de Path of Building." },
        { "poe.ninja", "https://poe.ninja/poe2/builds", "Builds de jugadores reales: abre un personaje, copia su código de Path of Building y pégalo aquí." } };
    static readonly Color Claro = Color.FromArgb(234, 244, 243), Hielo = Color.FromArgb(139, 228, 245), Hondo = Color.FromArgb(13, 32, 39), Medio = Color.FromArgb(28, 64, 76), Coral = Color.FromArgb(255, 155, 115);
    readonly string raiz;
    readonly Action reiniciar;
    readonly TextBox enlace, personaje;
    readonly ListView lista;
    readonly Label estado;
    readonly CheckBox filtro;
    readonly Button cargar, usar, crear, borrar;
    Process tarea;

    static string T(string s, params object[] a) { return Idioma.T(s, a); }

    public VentanaGuias(string raiz, string nombre, Action reiniciar)
    {
        this.raiz = raiz; this.reiniciar = reiniciar;
        Text = T("Mi guía") + " - " + T("Asistente PoE2");
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        AutoScaleDimensions = new SizeF(96, 96); AutoScaleMode = AutoScaleMode.Dpi;
        Font = new Font("Segoe UI", 11f);
        BackColor = Color.FromArgb(20, 48, 58); ForeColor = Claro;
        FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen; ClientSize = new Size(640, 640);

        Texto(T("Pega el enlace de tu guía"), 22, 18, 430, 30, 14f);
        var abrir = Boton(T("Abrir archivo..."), 468, 10, 150, false);
        abrir.Click += delegate
        {
            string bajadas = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
            using (var d = new OpenFileDialog { Filter = T("Builds descargadas") + " (*.build)|*.build", InitialDirectory = Directory.Exists(bajadas) ? bajadas : "" })
                if (d.ShowDialog(this) == DialogResult.OK) { enlace.Text = d.FileName; Cargar(); }
        };
        // tambien se puede arrastrar el archivo a la ventana
        AllowDrop = true;
        DragEnter += (s, e) => { if (tarea == null && Archivo(e.Data) != null) e.Effect = DragDropEffects.Copy; };
        DragDrop += (s, e) => { enlace.Text = Archivo(e.Data); Cargar(); };
        enlace = new TextBox { Location = new Point(22, 54), Size = new Size(476, 30), BackColor = Hondo, ForeColor = Claro, BorderStyle = BorderStyle.FixedSingle, MaxLength = int.MaxValue, AccessibleName = T("Enlace o código de la guía") };
        Controls.Add(enlace);
        cargar = Boton(T("Cargar"), 508, 52, 110, true);
        cargar.Click += delegate { Cargar(); };
        AcceptButton = cargar;
        filtro = new CheckBox { Text = T("Crear también el filtro de objetos para el juego"), Checked = true, Location = new Point(24, 92), Size = new Size(594, 28) };
        Controls.Add(filtro);

        estado = Texto("", 22, 124, 596, 112, 11f);
        estado.ForeColor = Hielo;

        Texto(T("¿No tienes guía? Elige una aquí:"), 22, 244, 596, 26, 11f);
        for (int i = 0; i < 4; i++)
        {
            int n = i;
            var b = Boton(Paginas[i, 0], 22 + i * 151, 274, 143, false);
            b.Click += delegate { Decir(T(Paginas[n, 2]), false); try { Process.Start(Paginas[n, 1]); } catch (Exception) { Decir(T("No pude abrir el navegador. La página es {}", Paginas[n, 1]), true); } };
        }

        Texto(T("Guías guardadas"), 22, 330, 596, 26, 11f);
        lista = new ListView { Location = new Point(22, 360), Size = new Size(596, 160), View = View.Details, FullRowSelect = true, MultiSelect = false, HideSelection = false, HeaderStyle = ColumnHeaderStyle.None, BackColor = Hondo, ForeColor = Claro, BorderStyle = BorderStyle.FixedSingle, AccessibleName = T("Guías guardadas") };
        lista.Columns.Add("", 330); lista.Columns.Add("", 140); lista.Columns.Add("", 100);
        lista.DoubleClick += delegate { usar.PerformClick(); };
        Controls.Add(lista);
        usar = Boton(T("Usar esta guía"), 22, 530, 150, false);
        crear = Boton(T("Crear filtro"), 180, 530, 130, false);
        borrar = Boton(T("Borrar"), 318, 530, 100, false);
        usar.Click += delegate { if (Elegida(true)) Correr("usar " + Id(), null, T("Cambiando de guía"), r => { Decir(T("Listo: ahora sigo «{}».", r[1]), false); Listar(); }); };
        crear.Click += delegate { if (Elegida(false)) Filtro(Id(), ""); };
        borrar.Click += delegate
        {
            if (Elegida(true) && MessageBox.Show(this, T("¿Borrar «{}»? Puedes volver a cargarla con su enlace.", lista.SelectedItems[0].Text), T("Borrar guía"), MessageBoxButtons.YesNo) == DialogResult.Yes)
                Correr("borrar " + Id(), null, T("Borrando"), r => { Decir(T("Guía borrada."), false); Listar(); });
        };

        Texto(T("Nombre de tu personaje"), 22, 591, 180, 28, 11f);
        personaje = new TextBox { Text = nombre, Location = new Point(208, 587), Size = new Size(210, 30), BackColor = Hondo, ForeColor = Claro, BorderStyle = BorderStyle.FixedSingle, MaxLength = 40, AccessibleName = T("Nombre de tu personaje") };
        Controls.Add(personaje);
        var guardar = Boton(T("Guardar nombre"), 428, 585, 190, false);
        guardar.Click += delegate
        {
            if (personaje.Text.Trim() == "") { Decir(T("Escribe el nombre de tu personaje, igual que en el juego."), true); return; }
            Correr("personaje", personaje.Text.Trim(), T("Guardando"), r => { Decir(T("Nombre guardado."), false); this.reiniciar(); });
        };

        string c = "";
        try { c = Archivo(Clipboard.GetDataObject()) ?? (Clipboard.ContainsText() ? Clipboard.GetText().Trim() : ""); } catch (ExternalException) { }
        if (EsGuia(c)) { enlace.Text = c; Decir(T("Encontré esto en lo que copiaste. Si es tu guía, toca Cargar."), false); }
        else Decir(T("Sirven las guías de Maxroll, los enlaces y códigos de Path of Building, las páginas que traigan uno y las builds descargadas (.build)."), false);
        Shown += delegate { Listar(); };
        FormClosed += delegate { var t = tarea; tarea = null; if (t != null) try { t.Kill(); } catch (InvalidOperationException) { } };
        Botones();
    }

    // La build descargada (.build) que se copio o se arrastro, o null.
    static string Archivo(IDataObject d)
    {
        var l = d == null ? null : d.GetData(DataFormats.FileDrop) as string[];
        return l == null ? null : Array.Find(l, f => f.EndsWith(".build", StringComparison.OrdinalIgnoreCase));
    }
    static bool EsGuia(string t)
    {
        if (t.TrimEnd('"').EndsWith(".build", StringComparison.OrdinalIgnoreCase) && File.Exists(t.Trim('"'))) return true;
        if (t.IndexOfAny(new[] { ' ', '\n' }) >= 0) return false;
        return System.Text.RegularExpressions.Regex.IsMatch(t, @"^https?://([\w-]+\.)*(maxroll\.gg/poe2|pobb\.in/\w|poe\.ninja/poe2/pob|mobalytics\.gg/poe-2|poe2db\.tw/(\w+/)?pob)", System.Text.RegularExpressions.RegexOptions.IgnoreCase)
            || t.Length > 500 && System.Text.RegularExpressions.Regex.IsMatch(t, @"^e[\w+/=-]+$");
    }
    Label Texto(string t, int x, int y, int an, int al, float tam)
    {
        var l = new Label { Text = t, Location = new Point(x, y), Size = new Size(an, al), Font = new Font("Segoe UI", tam), UseMnemonic = false };
        Controls.Add(l);
        return l;
    }
    Button Boton(string t, int x, int y, int an, bool fuerte)
    {
        var b = new Button { Text = t, Location = new Point(x, y), Size = new Size(an, 34), FlatStyle = FlatStyle.Flat, BackColor = fuerte ? Hielo : Medio, ForeColor = fuerte ? Color.FromArgb(6, 38, 46) : Claro };
        b.FlatAppearance.BorderSize = 0;
        Controls.Add(b);
        return b;
    }
    void Decir(string t, bool mal) { estado.ForeColor = mal ? Coral : Hielo; estado.Text = t; }
    string Id() { return (string)lista.SelectedItems[0].Tag; }
    // Comprueba que haya una guia elegida y, si hace falta, que no sea la que ya esta en uso.
    bool Elegida(bool otra)
    {
        if (tarea != null) return false;
        if (lista.SelectedItems.Count == 0) { Decir(T("Toca primero una guía de la lista."), true); return false; }
        if (otra && lista.SelectedItems[0].SubItems[2].Text != "") { Decir(T("Esa es la guía que ya estás usando."), true); return false; }
        return true;
    }
    void Botones()
    {
        cargar.Enabled = tarea == null;
    }

    void Cargar()
    {
        string t = enlace.Text.Trim();
        if (t == "") { Decir(T("Pega primero el enlace de una guía."), true); return; }
        Correr("cargar -", t, T("Abriendo la guía"), r =>
        {
            enlace.Text = "";
            string listo = T("Listo: ahora sigo «{}» ({}).", r[1], r[2]) + (r.Length > 3 && r[3] != "" ? " " + T("Ojo: {}", r[3]) : "");
            Decir(listo, false);
            if (filtro.Checked) Filtro(r[0], listo + "\n"); else Listar();
        });
    }
    void Filtro(string id, string antes)
    {
        Correr("filtro " + id, null, antes + T("Creando el filtro"), r =>
        {
            Decir(antes + T("Filtro creado. En el juego: Opciones, Juego, Filtro de objetos, y elige «{}».", r[0]), false);
            Listar();
        });
    }
    void Listar()
    {
        var filas = new List<string[]>();
        Correr("lista", null, null, r =>
        {
            lista.Items.Clear();
            foreach (var f in filas)
                lista.Items.Add(new ListViewItem(new[] { f[1], f[2], f[3] == "1" ? T("En uso") : "" }) { Tag = f[0], ForeColor = f[3] == "1" ? Hielo : Claro, Selected = f[3] == "1" });
        }, filas);
    }

    // Le pide algo al programa de guias sin congelar la ventana. Lee AVANCE, GUIA, LISTO y ERROR. Si un modo no puede, prueba una vez con el otro.
    void Correr(string orden, string entrada, string diciendo, Action<string[]> alTerminar, List<string[]> filas = null, bool? segundo = null)
    {
        if (tarea != null) return;
        if (diciendo != null) Decir(diciendo + "...", false);
        bool rapido = segundo ?? Modo.Rapido;
        Func<bool> otroModo = () =>
        {
            if (segundo != null || !Modo.Hay(!rapido)) return false;
            if (filas != null) filas.Clear();
            Correr(orden, entrada, diciendo, alTerminar, filas, !rapido);
            return true;
        };
        var p = new Process { StartInfo = Modo.Preparar(rapido, true, orden), EnableRaisingEvents = true };
        string fin = null;
        p.OutputDataReceived += (s, e) =>
        {
            if (e.Data == null)
            {
                string f = fin;
                EnVentana(delegate
                {
                    if (tarea != p) return;
                    tarea = null;
                    p.Dispose();
                    if (f == null && otroModo()) return;
                    if (f != null && f.StartsWith("LISTO")) alTerminar(f.Substring(Math.Min(6, f.Length)).Split('\t'));
                    else Decir(f != null ? f.Substring(6) : T("No pude terminar. Intenta otra vez."), true);
                    Botones();
                });
            }
            else if (e.Data.StartsWith("LISTO") || e.Data.StartsWith("ERROR ")) fin = e.Data;
            else if (e.Data.StartsWith("GUIA ") && filas != null) filas.Add(e.Data.Substring(5).Split('\t'));
            else if (e.Data.StartsWith("AVANCE ")) { string a = e.Data.Substring(7); EnVentana(delegate { if (tarea == p) Decir(a + "...", false); }); }
        };
        try
        {
            tarea = p;
            p.Start();
            p.BeginOutputReadLine();
            p.BeginErrorReadLine();
            var b = new UTF8Encoding(false).GetBytes(entrada ?? "");
            p.StandardInput.BaseStream.Write(b, 0, b.Length);
            p.StandardInput.Close();
        }
        catch (System.ComponentModel.Win32Exception) { tarea = null; if (!otroModo()) Decir(T("Falta Python en este PC."), true); }
        catch (IOException) { }
        Botones();
    }
    void EnVentana(Action a) { try { if (IsHandleCreated && !IsDisposed) BeginInvoke(a); } catch (InvalidOperationException) { } }
}

// Los dos programas que pueden hacer de asistente: Normal (Python) e I'mFast (Rust, mas rapido y liviano). Reciben lo mismo y contestan lo mismo.
static class Modo
{
    static string raiz;
    static Opciones opciones;
    static bool falloNormal, falloRapido; // no pudo: sigue el otro hasta que elijas de nuevo

    public static void Empezar(string r, Opciones o) { raiz = r; opciones = o; }
    public static string Nombre(bool rapido) { return rapido ? "I'mFast" : "Normal"; }
    public static string Programa { get { return Path.Combine(raiz, "imfast", "imfast.exe"); } }
    static string Python
    {
        get
        {
            string p = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Python\bin\python3.exe");
            if (File.Exists(p)) return p;
            foreach (string d in (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator))
                try
                {
                    p = Path.Combine(d.Trim('"'), "python.exe");
                    if (!d.Contains("WindowsApps") && File.Exists(p)) return p; // el de WindowsApps puede ser solo un acceso a la tienda
                }
                catch (ArgumentException) { }
            return null;
        }
    }
    public static bool Hay(bool rapido) { return rapido ? File.Exists(Programa) : Python != null; }
    static bool Sirve(bool rapido) { return !(rapido ? falloRapido : falloNormal) && Hay(rapido); }

    // El que toca ahora: el elegido, salvo que no este instalado o haya fallado.
    public static bool Rapido
    {
        get
        {
            bool elegido = opciones.Dato("modo", "normal") == "imfast";
            return Sirve(elegido) || !Sirve(!elegido) ? elegido : !elegido;
        }
    }
    public static void Elegido() { falloNormal = falloRapido = false; }
    // Ese no pudo. -> si queda el otro
    public static bool Fallo(bool rapido)
    {
        if (rapido) falloRapido = true; else falloNormal = true;
        return Sirve(!rapido);
    }

    public static ProcessStartInfo Preparar(bool rapido, bool guias, string orden)
    {
        string que = rapido ? (guias ? "guides " : "") + orden : "-u \"" + Path.Combine(raiz, "asistente", guias ? "guias.py" : "asistente.py") + "\" " + orden;
        var i = new ProcessStartInfo(rapido ? Programa : Python ?? "python", que)
        {
            WorkingDirectory = raiz, UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true,
            StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8
        };
        i.EnvironmentVariables["PATH"] = i.EnvironmentVariables["PATH"] + ";" + Path.Combine(raiz, "pob"); // la voz usa bibliotecas que no todo PC tiene: vienen con Path of Building
        return i;
    }
}

// Grupo de procesos de Windows: al terminar la aplicacion, Windows cierra tambien sus hijos.
static class Trabajo
{
    [StructLayout(LayoutKind.Sequential)]
    struct Basico { public long a, b; public uint Marcas; public UIntPtr c, d; public uint e; public UIntPtr f; public uint g, h; }
    [StructLayout(LayoutKind.Sequential)]
    struct Extendido { public Basico B; public ulong i, j, k, l, m, n; public UIntPtr o, p, q, r; }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateJobObject(IntPtr s, string n);
    [DllImport("kernel32.dll")] static extern bool SetInformationJobObject(IntPtr h, int t, ref Extendido i, int l);
    [DllImport("kernel32.dll")] static extern bool AssignProcessToJobObject(IntPtr h, IntPtr p);
    public static IntPtr Crear()
    {
        IntPtr h = CreateJobObject(IntPtr.Zero, null);
        var x = new Extendido();
        x.B.Marcas = 0x2000;
        SetInformationJobObject(h, 9, ref x, Marshal.SizeOf(typeof(Extendido)));
        return h;
    }
    public static void Asignar(IntPtr h, IntPtr p) { AssignProcessToJobObject(h, p); }
}
