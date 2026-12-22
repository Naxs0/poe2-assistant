using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

// La aplicacion se actualiza sola, sin preguntar ni avisar: al abrirse mira si hay una version nueva en GitHub, la baja, la comprueba y se reinicia con
// ella. Despues mira cada tres horas, y la pone cuando cierras el juego. Con lo mismo se baja lo que pesa: Path of Building la primera vez, y las voces.
// Solo acepta lo que este firmado con la clave de NAXSO, y si la version nueva no arranca, vuelve sola la de antes.
class Actualizador
{
    public const string CASA = "https://github.com/Naxs0/poe2-assistant";
    const string CLAVE = "<RSAKeyValue><Modulus>xkdm5Opw07BcCjanLA8mvmKU6P9CFX1EuY/fba19/SXg9pOWFO1nAvhSCTU3jE4Tm+rr34fHEHKkna5S3ZjuxZxPmxL8zxYV6WB9WoHp4pcHo2VuWfGtO41c8Idu592Il4O8b091J4/upl+yf//tENQ7nd0TQHP//Nnd1DFr7QNmgFPHXCL6/Ei3T+r7tv3wrrF5UqLUMfoSKpmO4imbZ+QNh4b0MeumsV76nUKfvfejeXhweElcnITSZB2Xy2jn4TuBJpliXRtqLi1cvUoUsMhdv6su0IuaNhVThPzUov2V6YG5UU9qSwzig1RWnMrlep43Dk5kBUeUqWoeOJfQAJrgCMsSHIeFkFSZZvsKdErJZLYHbusOZ1ogcRdXLno9S1WP2RGeQE5uDzSerrWZR4Lha0tYD6hLSphvbdSKj2q8wqLOhEkez+03MkfrBRdrkR0ZPmskQnO0WW6VtwXbHUa9hAVfXtrhuG5eKfdt2ykmxb8L3BLnccBEd2lxO+kZ</Modulus><Exponent>AQAB</Exponent></RSAKeyValue>";
    readonly string raiz, taller, exe = Application.ExecutablePath;
    readonly JavaScriptSerializer json = new JavaScriptSerializer { MaxJsonLength = int.MaxValue };
    readonly Dictionary<string, object> estado = new Dictionary<string, object>(); // lo que hay que recordar de un arranque a otro
    Dictionary<string, object> publicado; // lo que trae la ultima version publicada
    Thread hilo;
    public volatile bool Lista; // hay una version nueva, ya comprobada, esperando para ponerse
    public volatile string Que = "", Error;
    public long Van, Total;

    public Actualizador(string raiz)
    {
        this.raiz = raiz;
        taller = Path.Combine(raiz, "datos", "actualizar");
        ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072; // TLS 1.2
        try { estado = json.Deserialize<Dictionary<string, object>>(File.ReadAllText(Path.Combine(taller, "estado.json"))) ?? estado; } catch (Exception) { }
        try { Entender(File.ReadAllBytes(Path.Combine(taller, "publicado.txt"))); } catch (Exception) { }
    }

    public string Version { get { string f = Path.Combine(raiz, "version.txt"); return File.Exists(f) ? File.ReadAllText(f).Trim() : ""; } }
    public bool Ocupado { get { return hilo != null && hilo.IsAlive; } }
    public bool APrueba { get { return Dato(estado, "fase") == "a prueba"; } }
    static string Dato(Dictionary<string, object> d, string k) { object v; return d != null && d.TryGetValue(k, out v) && v != null ? Convert.ToString(v) : ""; }
    static IEnumerable<T> Todos<T>(Dictionary<string, object> d, string k) { object v; return d != null && d.TryGetValue(k, out v) && v is IEnumerable ? ((IEnumerable)v).OfType<T>() : new T[0]; }
    static bool Mayor(string a, string b) { Version x, y; return System.Version.TryParse(a, out x) && System.Version.TryParse(b, out y) && x > y; }

    void Guardar()
    {
        Directory.CreateDirectory(taller);
        string f = Path.Combine(taller, "estado.json");
        File.WriteAllText(f + ".nuevo", json.Serialize(estado));
        if (File.Exists(f)) File.Replace(f + ".nuevo", f, null); else File.Move(f + ".nuevo", f);
    }
    public void Anotar(string t)
    {
        try
        {
            string f = Path.Combine(raiz, "datos", "actualizar.log");
            if (File.Exists(f) && new FileInfo(f).Length > 100000) File.Delete(f);
            File.AppendAllText(f, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss  ") + t + "\r\n");
        }
        catch (Exception) { }
    }

    // ---------------------------------------------------------------- lo publicado
    // La primera linea es la firma de todo lo que sigue.
    void Entender(byte[] b)
    {
        int p = Array.IndexOf(b, (byte)'\n');
        if (p < 0) throw new InvalidDataException("no se entiende");
        byte[] texto = b.Skip(p + 1).ToArray();
        using (var rsa = new RSACryptoServiceProvider { PersistKeyInCsp = false })
        {
            rsa.FromXmlString(CLAVE);
            if (!rsa.VerifyData(texto, "SHA256", Convert.FromBase64String(Encoding.ASCII.GetString(b, 0, p).Trim()))) throw new InvalidDataException("la firma no es la nuestra");
        }
        publicado = json.Deserialize<Dictionary<string, object>>(Encoding.UTF8.GetString(texto));
    }
    void Leer()
    {
        string f = Path.Combine(taller, "publicado.txt");
        byte[] b;
        using (var r = Pedir(Environment.GetEnvironmentVariable("POE2_ACTUALIZAR") ?? CASA + "/releases/latest/download/update.txt", 0))
        using (var m = new MemoryStream()) { r.GetResponseStream().CopyTo(m); b = m.ToArray(); }
        Entender(b);
        Directory.CreateDirectory(taller);
        File.WriteAllBytes(f, b);
    }

    // Una parte esta puesta si sus archivos de muestra son los publicados: se mira el largo de los grandes y la huella de los chicos.
    IEnumerable<Dictionary<string, object>> Partes { get { return Todos<Dictionary<string, object>>(publicado, "partes"); } }
    bool Hay(Dictionary<string, object> parte) { return ((Dictionary<string, object>)parte["muestra"]).Keys.All(f => File.Exists(Sitio(f))); }
    bool AlDia(Dictionary<string, object> parte)
    {
        foreach (var m in (Dictionary<string, object>)parte["muestra"])
        {
            string f = Sitio(m.Key);
            if (!File.Exists(f) || (m.Value is string ? Huella(f) != (string)m.Value : new FileInfo(f).Length != Convert.ToInt64(m.Value))) return false;
        }
        return true;
    }
    static string Huella(string f)
    {
        using (var s = File.OpenRead(f)) using (var h = SHA256.Create()) return BitConverter.ToString(h.ComputeHash(s)).Replace("-", "").ToLower();
    }

    // Las voces publicadas que no estan puestas: nombre (es_AR-daniela-high) y cuanto pesan.
    public IEnumerable<KeyValuePair<string, long>> Voces
    {
        get { return Partes.Where(p => Dato(p, "voz").Contains("_") && !Hay(p)).Select(p => new KeyValuePair<string, long>(Dato(p, "voz"), Todos<Dictionary<string, object>>(p, "bajar").Sum(d => Convert.ToInt64(d["largo"])))).ToArray(); }
    }
    public bool FaltaLoPesado { get { return !File.Exists(Path.Combine(raiz, "pob", "lua51.dll")); } }

    // ---------------------------------------------------------------- buscar y bajar, en otro hilo
    void EnFondo(ThreadStart que)
    {
        if (Ocupado) return;
        Error = null;
        hilo = new Thread(() => { try { que(); } catch (Exception e) { Error = e.Message; Anotar("no se pudo: " + e.Message); } }) { IsBackground = true };
        hilo.Start();
    }
    // Mira si hay una version nueva. Si la hay, queda bajada y comprobada (Lista), sin tocar todavia nada de lo que esta en uso.
    public void Buscar()
    {
        if (Version == "" || Lista) return;
        EnFondo(() =>
        {
            Leer();
            string v = Dato(publicado, "version");
            if (!Mayor(v, Version) || v == Dato(estado, "mala")) return;
            Preparar(Partes.Where(p => (Dato(p, "siempre") == "True" || Hay(p)) && !AlDia(p)).ToList());
            Probar();
            Anotar("version " + v + " lista para ponerse");
            Lista = true;
        });
    }
    // La primera vez: Path of Building, la voz de ese idioma y su programa.
    public void Primera(string idioma)
    {
        EnFondo(() =>
        {
            Leer();
            Preparar(Partes.Where(p => (Dato(p, "siempre") == "True" && Dato(p, "nombre") != "") || Dato(p, "voz") == "*" || Dato(p, "primera") == idioma).Where(p => !AlDia(p)).ToList());
            Cambiar(false);
            Vaciar("bajado");
        });
    }
    // Una voz, cuando la eliges en el menu.
    public void TraerVoz(string voz) { EnFondo(() => { Leer(); Preparar(Partes.Where(p => (Dato(p, "voz") == voz || Dato(p, "voz") == "*") && !AlDia(p)).ToList()); Cambiar(false); Vaciar("bajado"); }); }

    static HttpWebResponse Pedir(string url, long desde)
    {
        var p = (HttpWebRequest)WebRequest.Create(url);
        p.UserAgent = "poe2-assistant";
        p.Timeout = 15000; p.ReadWriteTimeout = 30000;
        if (desde > 0) p.AddRange(desde);
        return (HttpWebResponse)p.GetResponse();
    }
    // Deja las partes bajadas, comprobadas y abiertas en el taller.
    void Preparar(List<Dictionary<string, object>> partes)
    {
        Vaciar("nuevo");
        var l = partes.SelectMany(p => Todos<Dictionary<string, object>>(p, "bajar").Select(d => new { nombre = Dato(p, "nombre"), d })).ToList();
        Total = l.Sum(x => Convert.ToInt64(x.d["largo"])); Van = 0;
        foreach (var x in l)
        {
            Que = x.nombre;
            string f = Bajar(Dato(x.d, "url"), Dato(x.d, "sha256"), Convert.ToInt64(x.d["largo"])), en = Dato(x.d, "en"), aqui = Dentro(Path.Combine(taller, "nuevo"), en);
            if (en != "" && !en.EndsWith("/")) { Directory.CreateDirectory(Path.GetDirectoryName(aqui)); File.Copy(f, aqui, true); continue; }
            using (var z = ZipFile.OpenRead(f))
                foreach (var e in z.Entries)
                {
                    if (e.FullName.EndsWith("/")) continue;
                    string a = Dentro(aqui, e.FullName);
                    Directory.CreateDirectory(Path.GetDirectoryName(a));
                    e.ExtractToFile(a, true);
                }
        }
        Que = "";
    }
    static string Dentro(string carpeta, string que)
    {
        string c = Path.GetFullPath(carpeta).TrimEnd('\\') + "\\", f = Path.GetFullPath(Path.Combine(c, que));
        if (!f.StartsWith(c, StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException("se sale de la carpeta: " + que);
        return f;
    }
    // Si se corta, sigue desde donde iba. Lo que no llega igual a lo publicado no se usa.
    string Bajar(string url, string huella, long largo)
    {
        string f = Path.Combine(taller, "bajado", huella);
        Directory.CreateDirectory(Path.GetDirectoryName(f));
        long antes = Van;
        for (int vez = 1; ; vez++)
            try
            {
                long ya = File.Exists(f) ? new FileInfo(f).Length : 0;
                if (ya < largo)
                    using (var r = Pedir(url, ya))
                    using (var de = r.GetResponseStream())
                    using (var a = new FileStream(f, r.StatusCode == HttpStatusCode.PartialContent ? FileMode.Append : FileMode.Create))
                    {
                        if (r.StatusCode != HttpStatusCode.PartialContent) ya = 0;
                        var b = new byte[65536];
                        for (int n; (n = de.Read(b, 0, b.Length)) > 0; ) { a.Write(b, 0, n); ya += n; Van = antes + ya; }
                    }
                if (new FileInfo(f).Length >= largo)
                {
                    if (Huella(f) == huella) { Van = antes + largo; return f; }
                    File.Delete(f);
                    throw new InvalidDataException("no llegó igual: " + url);
                }
                throw new IOException("se cortó: " + url);
            }
            catch (Exception)
            {
                if (vez >= 4) throw;
                Thread.Sleep(1500 * vez);
            }
    }
    // Antes de cambiar nada: que el programa nuevo abra en este PC.
    void Probar()
    {
        string f = Path.Combine(taller, "nuevo", "imfast", "imfast.exe");
        if (!File.Exists(f)) return;
        using (var p = Process.Start(new ProcessStartInfo(f, "guides lista") { UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, WorkingDirectory = Path.GetDirectoryName(f) }))
        {
            var t = p.StandardOutput.ReadToEndAsync();
            if (!p.WaitForExit(20000)) { p.Kill(); throw new InvalidDataException("la version nueva no contesta"); }
            if (!t.Result.Contains("LISTO")) throw new InvalidDataException("la version nueva no abre en este PC");
        }
    }

    // ---------------------------------------------------------------- cambiar lo de ahora por lo nuevo
    // El programa de la raiz es este mismo, se llame como se llame aqui.
    string Sitio(string f) { return f.IndexOfAny(new[] { '/', '\\' }) < 0 && f.EndsWith(".exe") ? exe : Path.Combine(raiz, f.Replace('/', '\\')); }
    static void Mover(string de, string a) { Directory.CreateDirectory(Path.GetDirectoryName(a)); File.Move(de, a); }
    // A un programa abierto no se le puede borrar, pero si cambiar el nombre.
    void Quitar(string f)
    {
        if (!File.Exists(f)) return;
        try { File.Delete(f); } catch (Exception) { Mover(f, Path.Combine(taller, "basura", Guid.NewGuid().ToString("N"))); }
    }
    void Vaciar(string carpeta)
    {
        string d = Path.Combine(taller, carpeta);
        if (!Directory.Exists(d)) return;
        foreach (string f in Directory.GetFiles(d, "*", SearchOption.AllDirectories)) if (carpeta == "basura") try { File.Delete(f); } catch (Exception) { } else Quitar(f);
        try { Directory.Delete(d, true); } catch (IOException) { } catch (UnauthorizedAccessException) { }
    }
    // Lo que habia queda guardado hasta saber que lo nuevo anda. aPrueba: es una version nueva, y no solo una parte que faltaba.
    void Cambiar(bool aPrueba)
    {
        string nuevo = Path.Combine(taller, "nuevo") + "\\", antes = Path.Combine(taller, "antes");
        if (!Directory.Exists(nuevo)) return;
        Vaciar("antes");
        var l = Directory.GetFiles(nuevo, "*", SearchOption.AllDirectories).Select(f => f.Substring(nuevo.Length)).ToList();
        estado["nuevos"] = l.Where(f => !File.Exists(Sitio(f))).ToList();
        if (aPrueba) l.AddRange(Todos<string>(publicado, "borrar").Select(f => f.Replace('/', '\\')).Where(f => !l.Contains(f) && File.Exists(Sitio(f))));
        estado["archivos"] = l;
        estado["fase"] = "cambiando";
        Guardar();
        foreach (string f in l)
        {
            if (File.Exists(Sitio(f))) Mover(Sitio(f), Path.Combine(antes, f));
            if (File.Exists(nuevo + f)) Mover(nuevo + f, Sitio(f));
        }
        estado["fase"] = aPrueba ? "a prueba" : "";
        Guardar();
        Vaciar("nuevo");
        if (!aPrueba) Vaciar("antes");
    }
    // Deja todo como estaba antes del ultimo cambio.
    void Volver()
    {
        string antes = Path.Combine(taller, "antes");
        var nuevos = new HashSet<string>(Todos<string>(estado, "nuevos"));
        foreach (string f in Todos<string>(estado, "archivos").ToList())
            if (File.Exists(Path.Combine(antes, f))) { Quitar(Sitio(f)); Mover(Path.Combine(antes, f), Sitio(f)); }
            else if (nuevos.Contains(f)) Quitar(Sitio(f));
        estado["fase"] = "";
        Guardar();
    }

    // ---------------------------------------------------------------- reiniciarse con la version nueva
    public const string TRAS = "--tras-actualizar";
    const string AQUI_ESTOY = "AsistentePoE2-listo";
    Process Abrir() { return Process.Start(new ProcessStartInfo(exe, TRAS) { WorkingDirectory = raiz, UseShellExecute = false }); }

    // Pone la version nueva y la abre. Este programa se queda mirando hasta que la nueva dice que esta en pie: si no lo logra, vuelve todo atras. -> si ya se puede cerrar este
    public bool Poner(Mutex unico)
    {
        string v = Dato(publicado, "version"), de = Version;
        Lista = false;
        estado["novedad"] = Todos<Dictionary<string, object>>(publicado, "novedades").LastOrDefault(n => Mayor(Dato(n, "version"), de));
        try { Cambiar(true); }
        catch (Exception e) { Anotar("no se pudo poner la version " + v + ": " + e.Message); Volver(); return false; } // un archivo en uso: se intenta otra vez mas adelante
        bool bien = false;
        using (var listo = new EventWaitHandle(false, EventResetMode.ManualReset, AQUI_ESTOY))
        {
            unico.ReleaseMutex();
            Process p = null;
            try
            {
                p = Abrir();
                for (int i = 0; i < 200 && !bien && !p.HasExited; i++) bien = listo.WaitOne(200);
                if (!bien && !p.HasExited) { p.Kill(); p.WaitForExit(5000); }
            }
            catch (Exception e) { Anotar("la version " + v + " no abre: " + e.Message); }
            if (bien) { Anotar("version " + de + " -> " + v); return true; }
            Descartar(v);
            try { unico.WaitOne(5000); } catch (AbandonedMutexException) { }
            return false;
        }
    }
    void Descartar(string v)
    {
        Volver();
        estado["mala"] = v; // esa version no se intenta mas: se espera la siguiente
        estado["novedad"] = null;
        Guardar();
        Anotar("la version " + v + " no anduvo: vuelve la " + Version);
    }
    // El asistente de la version nueva se cierra solo: vuelve la de antes, y se abre. -> si hay que cerrar este programa
    public bool Retroceder()
    {
        if (!APrueba) return false;
        Descartar(Version);
        Abrir().Dispose();
        return true;
    }
    // La version nueva ya esta en pie: el programa viejo se puede cerrar.
    public void AquiEstoy()
    {
        EventWaitHandle e;
        if (EventWaitHandle.TryOpenExisting(AQUI_ESTOY, out e)) using (e) e.Set();
    }
    // El asistente nuevo lleva un rato andando: la version de antes ya no hace falta.
    public void Confirmar()
    {
        if (!APrueba) return;
        estado["fase"] = "";
        Guardar();
        Vaciar("antes"); Vaciar("bajado");
    }
    // Al abrirse. Si el PC se apago justo en medio de un cambio, vuelve todo atras. -> si hay que abrirse de nuevo
    public bool Reparar()
    {
        Vaciar("basura");
        if (Dato(estado, "fase") != "cambiando") return false;
        Volver();
        Anotar("quedo un cambio a medias: vuelve la " + Version);
        Abrir().Dispose();
        return true;
    }
    // Lo que hay que contar de la version que se acaba de poner: solo si trae algo grande. Se dice una vez.
    public string Novedad(string idioma)
    {
        object n;
        if (!estado.TryGetValue("novedad", out n) || !(n is Dictionary<string, object>)) return "";
        var d = (Dictionary<string, object>)n;
        estado["novedad"] = null;
        Guardar();
        return Dato(d, idioma) != "" ? Dato(d, idioma) : Dato(d, "en");
    }
}

// La primera vez que se abre: baja lo que no viene con la aplicacion porque pesa.
class VentanaPreparar : Form
{
    readonly Actualizador act;
    readonly Label que = new Label(), cuanto = new Label();
    readonly ProgressBar barra = new ProgressBar();
    readonly Button boton = new Button();
    readonly System.Windows.Forms.Timer reloj = new System.Windows.Forms.Timer { Interval = 200 };
    static string T(string s, params object[] a) { return Idioma.T(s, a); }

    public VentanaPreparar(Actualizador act)
    {
        this.act = act;
        Text = T("Asistente PoE2");
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        AutoScaleDimensions = new SizeF(96, 96); AutoScaleMode = AutoScaleMode.Dpi;
        Font = new Font("Segoe UI", 11f);
        BackColor = Color.FromArgb(20, 48, 58); ForeColor = Color.FromArgb(234, 244, 243);
        FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen; ClientSize = new Size(520, 210);
        Controls.Add(new Label { Text = T("Preparando todo por primera vez"), Font = new Font("Segoe UI", 15f), Location = new Point(22, 18), Size = new Size(476, 34) });
        que.Location = new Point(22, 60); que.Size = new Size(476, 48);
        barra.Location = new Point(22, 114); barra.Size = new Size(476, 20); barra.Maximum = 1000;
        cuanto.Location = new Point(22, 150); cuanto.Size = new Size(340, 40); cuanto.ForeColor = Color.FromArgb(139, 228, 245);
        boton.Text = T("Salir"); boton.Location = new Point(388, 152); boton.Size = new Size(110, 36); boton.FlatStyle = FlatStyle.Flat; boton.BackColor = Color.FromArgb(28, 64, 76);
        boton.FlatAppearance.BorderSize = 0;
        boton.Click += delegate { if (act.Error != null) Empezar(); else Close(); };
        Controls.AddRange(new Control[] { que, barra, cuanto, boton });
        reloj.Tick += delegate { Mirar(); };
        FormClosed += delegate { reloj.Stop(); };
        Empezar();
    }
    void Empezar()
    {
        boton.Text = T("Salir");
        act.Primera(Idioma.Actual);
        Mirar();
        reloj.Start();
    }
    static string Megas(long n) { return (n / 1048576.0).ToString("0") + " MB"; }
    void Mirar()
    {
        if (act.Ocupado)
        {
            que.Text = act.Que == "" ? T("Un momento...") : T("Bajando {}. Es solo esta vez; puedes seguir usando el PC.", act.Que);
            barra.Value = act.Total > 0 ? (int)Math.Min(1000, act.Van * 1000 / act.Total) : 0;
            cuanto.Text = act.Total > 0 ? T("Van {} de {}", Megas(act.Van), Megas(act.Total)) : "";
            return;
        }
        reloj.Stop();
        if (act.Error == null) { DialogResult = DialogResult.OK; Close(); return; }
        que.Text = T("No pude bajar todo. Revisa tu internet y prueba otra vez: sigue desde donde iba.");
        cuanto.Text = act.Error.Length > 90 ? act.Error.Substring(0, 90) : act.Error;
        boton.Text = T("Reintentar");
    }
}
