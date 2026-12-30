# Crea "Asistente PoE2.exe" con el compilador de C# que trae Windows.
# Se puede ejecutar con la aplicacion abierta: la version nueva se usa al volver a abrirla.
param([string]$Salida) # otro archivo, para publicarlo
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$app = Split-Path -Parent $MyInvocation.MyCommand.Path
$raiz = Split-Path -Parent $app

# Icono: una flecha de hielo sobre fondo oscuro, en varios tamanos.
function New-Dibujo([int]$n) {
    $b = New-Object Drawing.Bitmap $n, $n
    $g = [Drawing.Graphics]::FromImage($b)
    $g.SmoothingMode = 'AntiAlias'
    $k = $n / 64.0
    $g.ScaleTransform($k, $k)
    $fondo = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(255, 20, 48, 58))
    $g.FillEllipse($fondo, 1, 1, 62, 62)
    $hielo = [Drawing.Color]::FromArgb(255, 139, 228, 245)
    $g.DrawEllipse((New-Object Drawing.Pen ($hielo, 2.5)), 2.5, 2.5, 59, 59)
    $p = New-Object Drawing.Pen ($hielo, 5)
    $p.StartCap = 'Round'
    $g.DrawLine($p, 18, 46, 38, 26)
    $br = New-Object Drawing.SolidBrush $hielo
    $g.FillPolygon($br, [Drawing.PointF[]]@((New-Object Drawing.PointF 49, 15), (New-Object Drawing.PointF 43, 37), (New-Object Drawing.PointF 27, 21)))
    $q = New-Object Drawing.Pen ([Drawing.Color]::White, 3.5)
    $g.DrawLine($q, 18, 46, 18, 38)
    $g.DrawLine($q, 18, 46, 26, 46)
    $g.Dispose()
    $m = New-Object IO.MemoryStream
    $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
    , $m.ToArray()
}
$tam = 16, 24, 32, 48, 64, 256
$png = @{}
foreach ($t in $tam) { $png[$t] = New-Dibujo $t }
$s = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $s
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$tam.Count)
$pos = 6 + 16 * $tam.Count
foreach ($t in $tam) {
    $w.Write([byte]($t % 256)); $w.Write([byte]($t % 256)); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$png[$t].Length); $w.Write([uint32]$pos); $pos += $png[$t].Length
}
foreach ($t in $tam) { $w.Write([byte[]]$png[$t]) }
[IO.File]::WriteAllBytes("$app\icono.ico", $s.ToArray())

$exe = "$raiz\Asistente PoE2.exe"
if ($Salida) { $exe = $Salida }
else {
    Get-ChildItem $raiz -Filter '*.exe.viejo*' | Remove-Item -ErrorAction SilentlyContinue
    if (Test-Path $exe) { Rename-Item $exe ("Asistente PoE2.exe.viejo" + (Get-Date -Format HHmmss)) }
}
$version = "$env:TEMP\version-asistente.cs"
"[assembly: System.Reflection.AssemblyVersion(""$((Get-Content "$raiz\version.txt").Trim()).0"")]" | Set-Content $version -Encoding UTF8
$de = 'System', 'System.Core', 'System.Drawing', 'System.Windows.Forms', 'Microsoft.CSharp', 'System.Web.Extensions', 'System.Security', 'System.IO.Compression', 'System.IO.Compression.FileSystem' | ForEach-Object { "/r:$_.dll" }
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /optimize+ /codepage:65001 "/win32icon:$app\icono.ico" "/out:$exe" $de "$app\AsistentePoE2.cs" "$app\Actualizador.cs" $version
if ($LASTEXITCODE) { throw 'No se pudo compilar' }
"Creado: $exe"
