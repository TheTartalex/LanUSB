@echo off
rem Ripara LanUSB: scarica da GitHub l'ultima versione pubblicata e la rimette
rem al suo posto. Ruolo, impostazioni e dispositivi restano come sono.
rem Il lavoro lo fa repair.ps1, qui accanto. Con /S nessuna attesa alla fine.
setlocal
title LanUSB
set "Q="
if /i "%~1"=="/S" set "Q=-S"
fltmc >nul 2>&1
if errorlevel 1 (
  rem Una sola conferma: installare un programma chiede l'amministratore.
  powershell.exe -NoProfile -Command "Start-Process -FilePath $env:ComSpec -ArgumentList '/c', ('\"\"' + '%~f0' + '\" %~1\"') -Verb RunAs" & exit /b
)
rem Tutto su una riga: l'installazione riscrive anche questo file.
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File "%~dp0repair.ps1" %Q% & exit /b
