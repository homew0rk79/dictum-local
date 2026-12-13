<#
.SYNOPSIS
  Graba las frases de phrases.json como WAV 16 kHz, mono, 16 bit (PCM) usando winmm/MCI.
  Sin dependencias externas. PowerShell 5.1.

.EXAMPLE
  .\record.ps1
  .\record.ps1 -Takes 3 -Only p01,p02,p13
#>
param(
  [int]$Takes = 2,
  [string[]]$Only = @(),
  [string]$OutDir = (Join-Path $env:LOCALAPPDATA 'dictum-eval\audio'),
  [string]$Phrases = (Join-Path $PSScriptRoot 'phrases.json')
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8

Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class DictumMci {
  [DllImport("winmm.dll", CharSet = CharSet.Unicode)]
  static extern int mciSendString(string cmd, StringBuilder ret, int retLen, IntPtr hwnd);
  [DllImport("winmm.dll", CharSet = CharSet.Unicode)]
  static extern bool mciGetErrorString(int err, StringBuilder buf, int len);
  public static string Send(string cmd) {
    var sb = new StringBuilder(256);
    int e = mciSendString(cmd, sb, sb.Capacity, IntPtr.Zero);
    if (e != 0) {
      var m = new StringBuilder(256);
      mciGetErrorString(e, m, m.Capacity);
      throw new Exception("MCI '" + cmd + "' fallo: " + m.ToString());
    }
    return sb.ToString();
  }
}
'@

function Start-Take([string]$alias) {
  [void][DictumMci]::Send("open new type waveaudio alias $alias")
  # El formato se fija DESPUES de abrir y ANTES de grabar, en UN solo comando:
  # MCI rechaza cambiar los parametros uno a uno (cada paso intermedio es un formato invalido).
  try {
    [void][DictumMci]::Send("set $alias time format ms bitspersample 16 channels 1 samplespersec 16000 bytespersec 32000 alignment 2")
    [void][DictumMci]::Send("record $alias")
  } catch {
    try { [void][DictumMci]::Send("close $alias") } catch {}
    throw
  }
}

function Stop-Take([string]$alias, [string]$path) {
  try {
    [void][DictumMci]::Send("stop $alias")
    [void][DictumMci]::Send("save $alias `"$path`"")
  } finally {
    try { [void][DictumMci]::Send("close $alias") } catch {}
  }
}

$items = Get-Content -LiteralPath $Phrases -Raw -Encoding UTF8 | ConvertFrom-Json
if ($Only.Count -gt 0) {
  $want = $Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ }
  $items = @($items | Where-Object { $want -contains $_.id })
}
if ($items.Count -eq 0) { throw 'Ninguna frase seleccionada.' }
New-Item -ItemType Directory -Force $OutDir | Out-Null

Write-Host ''
Write-Host "Frases: $($items.Count)  |  Tomas por frase: $Takes  |  Salida: $OutDir" -ForegroundColor Cyan
Write-Host 'Reglas:' -ForegroundColor Cyan
Write-Host '  - Las preguntas dilas con ENTONACION natural. NO leas los signos de puntuacion en voz alta.'
Write-Host '  - Las afirmaciones (mismas palabras, sin signos) dilas como afirmacion, con tono final descendente.'
Write-Host '  - Despues de pulsar Enter espera ~1 s antes de hablar; al terminar, calla ~1 s y pulsa Enter.'
Write-Host '  - Ctrl+C para cancelar cuando quieras (lo ya grabado se conserva).'
Write-Host ''

$n = 0
foreach ($it in $items) {
  for ($t = 1; $t -le $Takes; $t++) {
    $n++
    $file = Join-Path $OutDir ('{0}_t{1}.wav' -f $it.id, $t)
    Write-Host ('[{0}] {1}  toma {2}/{3}' -f $it.id, $it.category, $t, $Takes) -ForegroundColor Yellow
    Write-Host ('    >>> {0}' -f $it.text) -ForegroundColor White
    if (Test-Path -LiteralPath $file) {
      $r = Read-Host '    Ya existe. Enter = regrabar, s = saltar'
      if ($r -eq 's') { continue }
    }
    do {
      [void](Read-Host '    Enter para EMPEZAR (espera ~1 s antes de hablar)')
      Start-Take 'dictumrec'
      Write-Host '    * GRABANDO... habla y pulsa Enter al terminar (calla ~1 s antes)' -ForegroundColor Red
      [void](Read-Host)
      Stop-Take 'dictumrec' $file
      $again = Read-Host '    Enter = aceptar, r = repetir esta toma'
    } while ($again -eq 'r')
    Write-Host "    guardado: $file" -ForegroundColor Green
  }
}
Write-Host ''
Write-Host "Listo. Ahora: python -I -X utf8 run_eval.py --audio-dir `"$OutDir`"" -ForegroundColor Cyan
