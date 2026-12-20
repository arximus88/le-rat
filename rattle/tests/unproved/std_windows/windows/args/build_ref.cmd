@echo off
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
if not exist out mkdir out
cl /nologo /utf-8 /O1 ref_args.c /Fo:out\ /Fe:out\ref_c.exe || exit /b 1
cl /nologo /utf-8 /O1 /DSHELL ref_args.c /Fo:out\ /Fe:out\ref_shell.exe shell32.lib || exit /b 1
cl /nologo /utf-8 /O1 drive.c /Fo:out\ /Fe:out\drive.exe || exit /b 1
out\drive.exe out\ref_c.exe cases.txt > out\expected_c.txt
out\drive.exe out\ref_shell.exe cases.txt > out\expected_shell.txt
