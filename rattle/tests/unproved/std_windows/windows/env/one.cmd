@echo off
cd /d "%~dp0"
echo == environment
environment.exe "a b" "c\"d" e
echo exit=%errorlevel%
echo == environment, two processors
set RATTLE_CPUS=2
start "" /affinity 3 /wait /b environment.exe "a b" "c\"d" e
echo exit=%errorlevel%
set RATTLE_CPUS=
echo == paths
paths.exe
echo exit=%errorlevel%
echo == exitcode
exitcode.exe "a b" "c\"d" "é€"
echo exit=%errorlevel%
