"""Aloja el Lua de Path of Building sin ventana y ejecuta motor.lua.

Habla por stdin/stdout: una linea JSON por orden, una linea JSON por respuesta.
"""
import ctypes
import os
import sys

AQUI = os.path.dirname(os.path.abspath(__file__))
POB = os.path.join(os.path.dirname(AQUI), "pob")

os.chdir(POB)
os.add_dll_directory(POB)
os.environ["PATH"] = POB + os.pathsep + os.environ["PATH"]

lua = ctypes.CDLL(os.path.join(POB, "lua51.dll"))
lua.luaL_newstate.restype = ctypes.c_void_p
lua.luaL_openlibs.argtypes = [ctypes.c_void_p]
lua.luaL_loadfile.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
lua.lua_pcall.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int]
lua.lua_tolstring.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p]
lua.lua_tolstring.restype = ctypes.c_char_p

L = lua.luaL_newstate()
lua.luaL_openlibs(L)
if lua.luaL_loadfile(L, b"../motor/motor.lua") or lua.lua_pcall(L, 0, 0, 0):
    err = lua.lua_tolstring(L, -1, None) or b"error desconocido"
    sys.stderr.write("MOTOR: " + err.decode("utf-8", "replace") + "\n")
    sys.exit(1)
