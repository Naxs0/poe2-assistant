# Prueba la version publicada como si alguien la usara por primera vez: la baja, la abre, espera a que se prepare, carga una guia y abre un juego de mentira.
# La ejecuta GitHub en un Windows recien instalado (.github/workflows/check.yml). No es para tu PC: abre y cierra cosas.
param([string]$Guia = 'https://maxroll.gg/poe2/build-guides/lightning-arrow-deadeye-leveling-build-guide')
$ErrorActionPreference = 'Stop'; [Console]::OutputEncoding = [Text.Encoding]::UTF8
$t = $env:RUNNER_TEMP; if (-not $t) { throw 'Esto es para GitHub' }
$en = "$t\PoE2 Assistant"; $fotos = "$t\fotos"; $script:mal = 0
New-Item -ItemType Directory -Force $fotos, "$t\juego\logs", "$([Environment]::GetFolderPath('MyDocuments'))\My Games\Path of Exile 2" | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
function Caso($que, $bien, $dato) { if (-not $bien) { $script:mal++ }; Write-Host ('{0} {1}  {2}' -f $(if ($bien) { 'BIEN' } else { 'MAL ' }), $que, $dato) }
function Espera([scriptblock]$que, [int]$segundos) { $r = [Diagnostics.Stopwatch]::StartNew(); while ($r.Elapsed.TotalSeconds -lt $segundos) { if (& $que) { return [Math]::Max(0.1, [Math]::Round($r.Elapsed.TotalSeconds, 1)) }; Start-Sleep -Milliseconds 250 } }
function Foto($n) {
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose(); $i.Save("$fotos\$n.png")
}
function Texto($f) { if (Test-Path $f) { $s = New-Object IO.StreamReader ([IO.File]::Open($f, 'Open', 'Read', 'ReadWrite')); try { $s.ReadToEnd() } finally { $s.Dispose() } } else { '' } }
function Guias($orden, $entrada) { $env:PATH += ";$en\pob"; Push-Location $en; try { $entrada | & "$en\imfast\imfast.exe" guides $orden.Split(' ') | Out-String } finally { Pop-Location } }

Invoke-WebRequest 'https://github.com/Naxs0/poe2-assistant/releases/latest/download/PoE2-Assistant.zip' -OutFile "$t\app.zip" -UseBasicParsing
Expand-Archive "$t\app.zip" $en
"Version $((Get-Content "$en\version.txt").Trim()), $([Environment]::OSVersion.VersionString), idioma $((Get-UICulture).Name)"
$app = Start-Process "$en\PoE2 Assistant.exe" -PassThru
Start-Sleep 3; Foto '1-preparando'
$s = Espera { (Test-Path "$en\pob\lua51.dll") -and (Test-Path "$en\voz\piper\piper.exe") -and (Test-Path "$en\voz\voces\*.onnx") } 300
Start-Sleep 4; Foto '2-lista'
Caso 'baja sola lo que pesa y queda abierta' ($s -and -not $app.HasExited) "$s s; $((Get-ChildItem "$en\voz\voces" -ErrorAction SilentlyContinue).Name -join ', ')"

$r = Guias 'cargar -' $Guia
Caso 'carga una guia desde su enlace' ($r -match '(?m)^LISTO') (($r.Trim() -split "`n")[-1])
$r = Guias 'filtro' ''
Caso 'crea el filtro' ($r -match '(?m)^LISTO') (($r.Trim() -split "`n")[-1])
$voz = (Get-ChildItem "$en\voz\voces\*.onnx")[0].FullName
cmd /c "echo The assistant is ready.| ""$en\voz\piper\piper.exe"" -m ""$voz"" -f ""$t\voz.wav"" 2>nul" | Out-Null
Caso 'la voz habla' ((Test-Path "$t\voz.wav") -and (Get-Item "$t\voz.wav").Length -gt 30000) ''

Add-Type -OutputAssembly "$t\juego\PathOfExile_prueba.exe" -OutputType WindowsApplication -TypeDefinition 'class Juego { static void Main() { System.Threading.Thread.Sleep(600000); } }'
[IO.File]::WriteAllText("$t\juego\logs\Client.txt", "$(Get-Date -Format 'yyyy/MM/dd HH:mm:ss') 1 1 [INFO Client 1] : Tester (Ranger) is now level 2`r`n")
$juego = Start-Process "$t\juego\PathOfExile_prueba.exe" -PassThru
$s = Espera { (Texto "$en\datos\asistente.log") -match '> ' } 40
Start-Sleep 2; Foto '3-jugando'
Caso 'se enciende con el juego y avisa' $s "$s s; $(((Texto "$en\datos\asistente.log") -split "`n" | Where-Object { $_ -match '> ' } | Select-Object -First 1))"
Stop-Process -Id $juego.Id
Caso 'se apaga con el juego' (Espera { -not (Get-Process imfast -ErrorAction SilentlyContinue) } 30) ''
Caso 'y sigue lista para la proxima' (-not $app.HasExited) ''
Stop-Process -Id $app.Id
foreach ($f in 'actualizar.log', 'asistente.log', 'motor.log') { "---- $f"; Texto "$en\datos\$f" }
"$script:mal fallos"
exit $script:mal
