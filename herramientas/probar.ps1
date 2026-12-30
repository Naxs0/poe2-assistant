# Prueba una version publicada como si alguien la usara por primera vez: la baja, la abre, espera a que se prepare, carga una guia, abre un juego de mentira y
# usa los atajos, en los dos modos. Con $env:TAG prueba esa version, aunque todavia no se le ofrezca a nadie, y tambien que la anterior se actualice sola a ella.
# La ejecuta GitHub en un Windows recien instalado (.github/workflows/check.yml). No es para tu PC: abre y cierra cosas y aprieta teclas.
param([string]$Guia = 'https://maxroll.gg/poe2/build-guides/lightning-arrow-deadeye-leveling-build-guide')
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; [Console]::OutputEncoding = [Text.Encoding]::UTF8
$t = $env:RUNNER_TEMP; if (-not $t) { throw 'Esto es para GitHub' }
$casa = 'https://github.com/Naxs0/poe2-assistant/releases'; $ultima = "$casa/latest/download"; $esta = if ($env:TAG) { "$casa/download/$env:TAG" } else { $ultima }
$fotos = "$t\fotos"; $registro = "$t\juego\logs\Client.txt"; $script:mal = 0
New-Item -ItemType Directory -Force $fotos, "$t\juego\logs", "$([Environment]::GetFolderPath('MyDocuments'))\My Games\Path of Exile 2" | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, Microsoft.VisualBasic

function Caso($que, $bien, $dato) { if (-not $bien) { $script:mal++ }; Write-Host ('{0} {1}  {2}' -f $(if ($bien) { 'BIEN' } else { 'MAL ' }), $que, $dato) }
function Espera([scriptblock]$que, [int]$segundos) { $r = [Diagnostics.Stopwatch]::StartNew(); while ($r.Elapsed.TotalSeconds -lt $segundos) { if (& $que) { return [Math]::Max(0.1, [Math]::Round($r.Elapsed.TotalSeconds, 1)) }; Start-Sleep -Milliseconds 200 } }
function Texto($f) { if (Test-Path $f) { $s = New-Object IO.StreamReader ([IO.File]::Open($f, 'Open', 'Read', 'ReadWrite')); try { $s.ReadToEnd() } finally { $s.Dispose() } } else { '' } }
function Foto($n) {
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose(); $i.Save("$fotos\$n.png")
}
function Instalar($de, $en) { Invoke-WebRequest "$de/PoE2-Assistant.zip" -OutFile "$en.zip" -UseBasicParsing; Expand-Archive "$en.zip" $en }
function Abrir($en, $lista) { $env:POE2_ACTUALIZAR = "$lista/update.txt"; Start-Process "$en\PoE2 Assistant.exe" -PassThru }
function Cerrar { Get-Process 'PoE2 Assistant' -ErrorAction SilentlyContinue | Stop-Process -Force; Espera { -not (Get-Process 'PoE2 Assistant', imfast, piper -ErrorAction SilentlyContinue) } 10 | Out-Null }
function Preparada($en) { Espera { (Test-Path "$en\pob\lua51.dll") -and (Test-Path "$en\voz\piper\piper.exe") -and (Test-Path "$en\voz\voces\*.onnx") -and (Test-Path "$en\voz\voces\*.json") } 300 }
function Version($en) { (Get-Content "$en\version.txt").Trim() }
function Guias($orden, $entrada) { Push-Location $en; try { $entrada | & "$en\imfast\imfast.exe" guides $orden.Split(' ') | Out-String } finally { Pop-Location } }
function Delante($programa) { [Microsoft.VisualBasic.Interaction]::AppActivate($programa.Id); Start-Sleep -Milliseconds 500 }
function QuienVa { $p = 0; $null = [Prueba.Ventanas]::GetWindowThreadProcessId([Prueba.Ventanas]::GetForegroundWindow(), [ref]$p); $p }
function Avisos { @((Texto "$en\datos\asistente.log") -split "`r?`n" | Where-Object { $_ -match '^\S+\s+> ' }) }
function Anota($que) { [IO.File]::AppendAllText($registro, "$(Get-Date -Format 'yyyy/MM/dd HH:mm:ss') 1 1 $que`r`n") }
# Hace algo y espera el aviso que tiene que salir.
function Avisa($que, [scriptblock]$hacer, $debe) {
    $antes = (Avisos).Count; & $hacer
    $s = Espera { (Avisos).Count -gt $antes } 12; Start-Sleep -Milliseconds 700
    $dijo = (Avisos | Select-Object -Skip $antes) -join ' / '
    Caso $que ($s -and $dijo -match $debe) "$s s; $dijo"
}
function Jugar($modo) {
    if (Test-Path "$en\datos\asistente.log") { Move-Item "$en\datos\asistente.log" "$en\datos\la vez anterior.log" } # solo cuentan los avisos de esta vez
    [IO.File]::WriteAllText($registro, ''); Anota '[DEBUG Client 1] Generating level 1 area "G1_1" with seed 1'
    $juego = Start-Process "$t\juego\PathOfExile_prueba.exe" -PassThru; $null = $juego.WaitForInputIdle(5000); Start-Sleep -Milliseconds 500; Delante $juego
    Avisa "${modo}: se enciende con el juego y dice que falta la cuenta" { } "account isn't connected"
    Start-Sleep 1; Foto "$modo-jugando"
    $s = Espera { Get-ChildItem "$en\voz\dicho*.wav" -ErrorAction SilentlyContinue | Where-Object Length -gt 30000 } 15
    Caso "${modo}: lo dice con la voz natural" ($s -and (Texto "$en\datos\asistente.log") -notmatch 'Voz natural no disponible') "$s s"
    Avisa "${modo}: entras a otra zona" { Anota '[DEBUG Client 1] Generating level 1 area "G1_2" with seed 1' } 'Clearfell'
    $n = (Avisos).Count; Anota '[INFO Client 1] : Tester (Ranger) is now level 2'; Start-Sleep 6
    Caso "${modo}: subes de nivel sin la cuenta y no inventa nada" ((Avisos).Count -eq $n) ((Avisos | Select-Object -Skip $n) -join ' / ')
    Caso "${modo}: el juego sigue delante" ((QuienVa) -eq $juego.Id) "$((Get-Process -Id (QuienVa) -ErrorAction SilentlyContinue).ProcessName)"
    Avisa "${modo}: Ctrl+Alt+Q" { [Windows.Forms.SendKeys]::SendWait('^%q') } 'Clearfell'
    foreach ($k in 'w', 'e', 'r') { Avisa "${modo}: Ctrl+Alt+$($k.ToUpper())" { [Windows.Forms.SendKeys]::SendWait("^%$k") } "account isn't connected" }
    Avisa "${modo}: Ctrl+Alt+A" { [Windows.Forms.SendKeys]::SendWait('^%a') } 'shortcuts'
    $objetos = @{ 'una moneda' = "Item Class: Stackable Currency`r`nRarity: Currency`r`nDivine Orb`r`n--------`r`nStack Size: 1/10`r`n"
                  'un unico sin identificar' = "Item Class: Belts`r`nRarity: Unique`r`nHeavy Belt`r`n--------`r`nItem Level: 60`r`n--------`r`nUnidentified`r`n"
                  'un casco' = "Item Class: Helmets`r`nRarity: Rare`r`nDoom Shell`r`nRusted Greathelm`r`n--------`r`nItem Level: 12`r`n--------`r`n+30 to maximum Life`r`n+20% to Fire Resistance`r`n" }
    foreach ($o in $objetos.Keys) {
        [IO.File]::WriteAllText("$t\juego\objeto.txt", $objetos[$o])
        Avisa "${modo}: copias en el juego $o" { [Windows.Forms.SendKeys]::SendWait('^c') } 'Worth|worth|Identify|Not for|calculate|Keep|connected'
    }
    [IO.File]::WriteAllText("$t\juego\objeto.txt", "Item Class: Quest Items`r`nRarity: Quest`r`nSacrificial Heart`r`n--------`r`nStill beating`r`n")
    Avisa "${modo}: copias en el juego un objeto de mision y dice a donde va" { [Windows.Forms.SendKeys]::SendWait('^c') } 'Sacrificial Heart\. .*Aggorat.*2 passive points'
    Foto "$modo-objeto"
    $otro = Start-Process "$t\juego\otro.exe" 'Otro' -PassThru; $null = $otro.WaitForInputIdle(5000); Start-Sleep 1; Delante $otro
    $n = (Avisos).Count; $bien = (QuienVa) -eq $otro.Id; $dato = ''
    foreach ($i in 1..5) { try { Set-Clipboard "text $i" } catch { $bien = $false; $dato = "$_" }; Start-Sleep -Milliseconds 300 }
    Caso "${modo}: no estorba cuando otro programa copia, ni contesta si no es un objeto" ($bien -and (Avisos).Count -eq $n) $dato
    Avisa "${modo}: copias un objeto desde otro programa" { Set-Clipboard $objetos['una moneda'] } 'Worth|worth'
    $n = (Avisos).Count # AltGr+Q como la manda un teclado: Ctrl izquierdo, Alt derecho y la letra
    foreach ($p in @(0xA2, 0x1D, 0), @(0xA5, 0x38, 1), @(0x51, 0x10, 0), @(0x51, 0x10, 2), @(0xA5, 0x38, 3), @(0xA2, 0x1D, 2)) { [Prueba.Ventanas]::keybd_event($p[0], $p[1], $p[2], [UIntPtr]::Zero); Start-Sleep -Milliseconds 50 }
    $s = Espera { (Texto "$t\juego\escrito.txt") -match 'escribe @' } 5
    Caso "${modo}: en otro programa AltGr+Q escribe la arroba" ($s -and (Avisos).Count -eq $n) ((Texto "$t\juego\escrito.txt") -replace "`r?`n", ' | ')
    Foto "$modo-otro"
    Avisa "${modo}: y los demas atajos siguen" { [Windows.Forms.SendKeys]::SendWait('^%w') } "account isn't connected"
    Stop-Process -Id $otro.Id; Start-Sleep -Milliseconds 500; Delante $juego
    Avisa "${modo}: de vuelta en el juego, Ctrl+Alt+Q contesta" { [Windows.Forms.SendKeys]::SendWait('^%q') } 'Clearfell'
    Remove-Item "$t\juego\escrito.txt" -ErrorAction SilentlyContinue
    Caso "${modo}: sin errores" ((Texto "$en\datos\asistente.log") -notmatch 'Traceback|panicked|Something went wrong|Error:') ''
    Stop-Process -Id $juego.Id
    Caso "${modo}: se apaga con el juego" (Espera { -not (Get-CimInstance Win32_Process -Filter "Name='imfast.exe' or Name='python.exe'" | Where-Object CommandLine -match '--app') } 45) ''
}

# el teclado latinoamericano, donde la arroba es AltGr+Q, que para Windows es lo mismo que Ctrl+Alt+Q
$l = Get-WinUserLanguageList; $l[0].InputMethodTips.Clear(); $l[0].InputMethodTips.Add('0409:0000080A'); Set-WinUserLanguageList $l -Force; Set-WinDefaultInputMethodOverride '0409:0000080A'

# el juego de mentira: una ventana con su nombre que, con Ctrl+C, copia el objeto que haya en objeto.txt. Con otro nombre, un programa donde escribir
Add-Type -OutputAssembly "$t\juego\PathOfExile_prueba.exe" -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @'
using System; using System.IO; using System.Runtime.InteropServices; using System.Windows.Forms;
class Juego : Form
{
    [DllImport("user32.dll")] static extern bool OpenClipboard(IntPtr h);
    [DllImport("user32.dll")] static extern bool EmptyClipboard();
    [DllImport("user32.dll")] static extern IntPtr SetClipboardData(uint formato, IntPtr datos);
    [DllImport("user32.dll")] static extern bool CloseClipboard();
    Juego() { Text = "Path of Exile 2"; ClientSize = new System.Drawing.Size(1000, 640); StartPosition = FormStartPosition.CenterScreen; BackColor = System.Drawing.Color.Black; KeyPreview = true; }
    protected override void OnKeyDown(KeyEventArgs e)
    {
        base.OnKeyDown(e);
        if (!e.Control || e.KeyCode != Keys.C || !OpenClipboard(Handle)) return;
        EmptyClipboard(); SetClipboardData(13, Marshal.StringToHGlobalUni(File.ReadAllText(Path.Combine(Application.StartupPath, "objeto.txt")))); CloseClipboard();
    }
    [STAThread] static void Main(string[] nombre)
    {
        var j = new Juego();
        if (nombre.Length > 0)
        {
            j.Text = nombre[0];
            var t = new TextBox { Dock = DockStyle.Bottom };
            string a = Path.Combine(Application.StartupPath, "escrito.txt");
            File.AppendAllText(a, "teclado " + InputLanguage.CurrentInputLanguage.Handle.ToInt64().ToString("X") + "\r\n");
            t.KeyDown += (s, e) => File.AppendAllText(a, "baja " + e.KeyData + "\r\n");
            t.KeyPress += (s, e) => File.AppendAllText(a, "escribe " + e.KeyChar + "\r\n");
            j.Controls.Add(t); j.ActiveControl = t;
        }
        Application.Run(j);
    }
}
'@
Copy-Item "$t\juego\PathOfExile_prueba.exe" "$t\juego\otro.exe"
Add-Type -Namespace Prueba -Name Ventanas -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint proceso); [DllImport("user32.dll")] public static extern void keybd_event(byte tecla, byte codigo, uint como, UIntPtr extra);'
"$([Environment]::OSVersion.VersionString), idioma $((Get-UICulture).Name)"

if ($env:TAG) {
    $en = "$t\anterior"; Instalar $ultima $en; $v = Version $en
    $null = Abrir $en $ultima; $null = Preparada $en; Start-Sleep 5; Cerrar
    $env:PATH += ";$en\pob"; $null = Guias 'cargar -' $Guia; $antes = Texto "$en\datos\guia.json"
    $null = Abrir $en $esta
    $s = Espera { "v$(Version $en)" -eq $env:TAG } 90; Start-Sleep 6
    Caso "la $v se actualiza sola a $env:TAG" ($s -and (Get-Process 'PoE2 Assistant' -ErrorAction SilentlyContinue)) "$s s; $((Texto "$en\datos\actualizar\actualizar.log") + (Texto "$en\datos\actualizar.log"))"
    Caso '  y conserva la guia que tenias' ($antes.Length -gt 1000 -and (Texto "$en\datos\guia.json") -eq $antes) "$($antes.Length) letras"
    $s = Espera { Test-Path "$env:APPDATA\PoE2 Assistant\datos\guia.json" } 10
    Caso '  y la guarda tambien aparte' ($s -and (Texto "$env:APPDATA\PoE2 Assistant\datos\guia.json") -eq $antes) "$s s"
    Cerrar
    Remove-Item "$env:APPDATA\PoE2 Assistant" -Recurse -Force -ErrorAction SilentlyContinue # lo que sigue es para quien la usa por primera vez
}

# en una carpeta con tildes y otras letras, como la de quien se llama Jose con tilde (con numeros, porque PowerShell lee mal las letras de este archivo)
$en = "$t\Jos$([char]0xE9) $([char]0x65E5)$([char]0x672C)\PoE2 Assistant"; $null = New-Item -ItemType Directory -Force (Split-Path $en); Instalar $esta $en; $env:PATH += ";$en\pob"
"Version $(Version $en)"
$app = Abrir $en $esta; Start-Sleep 2; Foto '1-preparando'
$s = Preparada $en; Start-Sleep 5; Foto '2-lista'
Caso 'baja sola lo que pesa y queda abierta' ($s -and -not $app.HasExited) "$s s; $((Get-ChildItem "$en\voz\voces" -ErrorAction SilentlyContinue).Name -join ', ')"
$r = Guias 'cargar -' 'hello'
Caso 'algo que no es una guia: lo explica' ($r -match '(?m)^ERROR .*Path of Building') $r.Trim()
$r = Guias 'cargar -' $Guia
Caso 'carga la primera guia desde su enlace' ($r -match '(?m)^LISTO') (($r.Trim() -split "`n")[-1])
$r = Guias 'filtro' ''
Caso 'crea el filtro' ($r -match '(?m)^LISTO') (($r.Trim() -split "`n")[-1])
Jugar "I'mFast"
Caso 'y sigue lista para la proxima' (-not $app.HasExited) ''
Cerrar

python -m pip install --quiet --disable-pip-version-check numpy scipy pillow
$c = Texto "$en\config.json"; if ($c -notmatch '"modo"\s*:\s*"imfast"') { throw "No esta en I'mFast: $c" }
[IO.File]::WriteAllText("$en\config.json", ($c -replace '("modo"\s*:\s*)"imfast"', '$1"normal"'))
$null = Abrir $en $esta; Start-Sleep 3
Jugar 'Normal'
Cerrar
# la pantalla para conectar la cuenta, como la abre el menu
$app = [Reflection.Assembly]::LoadFile("$en\PoE2 Assistant.exe").GetType('App').GetMethod('EnEsaPantalla', [Reflection.BindingFlags]'NonPublic, Static')
$null = $app.Invoke($null, @("$en\pob", 'Connect my account'))
$p = Start-Process "$en\pob\Path of Building-PoE2.exe" -WorkingDirectory "$en\pob" -PassThru; Start-Sleep 20; Foto 'conectar'
Caso 'Path of Building abre para conectar la cuenta' (-not $p.HasExited) ''
if (-not $p.HasExited) { Stop-Process -Id $p.Id }
# quien la baja otra vez y la descomprime en otra carpeta sigue con su guia y sus opciones
$otra = "$t\otra carpeta"; Instalar $esta $otra; Copy-Item "$en\pob", "$en\voz" $otra -Recurse
$null = Abrir $otra $esta; $s = Espera { Test-Path "$otra\datos\guia.json" } 20; Start-Sleep 2; Foto 'otra-carpeta'
Caso 'en otra carpeta conserva la guia y las opciones' ($s -and (Texto "$otra\datos\guia.json") -eq (Texto "$en\datos\guia.json") -and (Texto "$otra\config.json") -match '"normal"') "$s s"
Cerrar
Get-ChildItem "$en\datos\*.log", "$en\datos\actualizar\*.log" -ErrorAction SilentlyContinue | ForEach-Object { "---- $($_.Name)"; (Texto $_.FullName) -split "`r?`n" | Where-Object { $_ -notmatch 'not found\.\.\.|^missing node' } }
"$script:mal fallos"
exit $script:mal
