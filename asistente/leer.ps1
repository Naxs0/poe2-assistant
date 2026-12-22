# Lee el texto de una imagen con el lector que trae Windows (sin internet). Una ruta por linea; responde una linea JSON.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[void][Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
[void][Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType = WindowsRuntime]
[void][Windows.Storage.Streams.IRandomAccessStream, Windows.Foundation, ContentType = WindowsRuntime]
$tarea = [WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Esperar($op, $tipo) { $t = $tarea.MakeGenericMethod($tipo).Invoke($null, @($op)); [void]$t.Wait(10000); $t.Result }
$motor = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
if (-not $motor) { $motor = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages[0]) }
if (-not $motor) { [Console]::WriteLine('SIN_LECTOR'); exit }
[Console]::WriteLine('LISTO')
while ($null -ne ($ruta = [Console]::In.ReadLine())) {
  try {
    $f = [IO.File]::OpenRead($ruta)
    try {
      $s = [IO.WindowsRuntimeStreamExtensions]::AsRandomAccessStream($f)
      $d = Esperar ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($s)) ([Windows.Graphics.Imaging.BitmapDecoder])
      $b = Esperar ($d.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
      $r = Esperar ($motor.RecognizeAsync($b)) ([Windows.Media.Ocr.OcrResult])
    } finally { $f.Dispose() }
    # el JSON se arma a mano: ConvertTo-Json deshace las listas de un solo elemento
    $l = foreach ($x in $r.Lines) { '[' + ((@($x.Words) | ForEach-Object { '[' + (ConvertTo-Json ([string]$_.Text) -Compress) + ',' + [int]$_.BoundingRect.X + ',' + [int]$_.BoundingRect.Y + ',' + [int]$_.BoundingRect.Width + ',' + [int]$_.BoundingRect.Height + ']' }) -join ',') + ']' }
    [Console]::WriteLine('{"lineas":[' + (@($l) -join ',') + ']}')
  } catch { [Console]::WriteLine('{"error":"lectura"}') }
}
