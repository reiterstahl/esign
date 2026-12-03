@echo off
setlocal
pushd "%~dp0.." || exit /b 1

set "PYTHON_FIRMA=.venv\Scripts\python.exe"
if not exist "%PYTHON_FIRMA%" (
    py -3.11 -m venv .venv
    if errorlevel 1 (
        echo Hace falta Python 3.11 de 64 bits con el lanzador py.
        goto :error
    )
)

echo Preparando las dependencias de eSign...
"%PYTHON_FIRMA%" -m pip install --disable-pip-version-check --quiet -r requirements.txt
if errorlevel 1 goto :error

"%PYTHON_FIRMA%" firma_app.py %*
if errorlevel 1 goto :error
popd
exit /b 0

:error
echo eSign no pudo abrirse. Revisa el mensaje anterior.
if not defined CI pause
popd
exit /b 1
