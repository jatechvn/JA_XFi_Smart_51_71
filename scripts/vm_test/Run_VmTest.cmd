@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Run_VmTest.ps1" %*
set "VM_TEST_EXIT=%ERRORLEVEL%"
pause
exit /b %VM_TEST_EXIT%
