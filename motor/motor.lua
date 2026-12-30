-- Motor: ejecuta Path of Building (PoE2) sin ventana y responde ordenes JSON por stdin/stdout.
-- El directorio de trabajo es la carpeta de Path of Building.
-- No toca el juego: solo usa el importador y el calculador del propio Path of Building.

package.path = "./lua/?.lua;./?.lua;./lua/?/init.lua;" .. package.path
package.cpath = "./?.dll;" .. package.cpath
arg = arg or {}
local salida = io.stdout
local function log(...) io.stderr:write(table.concat({ ... }, " "), "\n") io.stderr:flush() end
print = function(...) local t = {} for i = 1, select("#", ...) do t[i] = tostring((select(i, ...))) end log(unpack(t)) end

---------------------------------------------------------------- Memoria
-- Lua limpia tarde y el proceso no devuelve lo que ya inflo: sin esto pasa de 400 MB. Se limpia al ir cargando y despues de contestar, cuando nadie espera.
local limpioEn = 0
local function limpiar(mb)
	if collectgarbage("count") - limpioEn > mb * 1024 then collectgarbage() limpioEn = collectgarbage("count") end
end
package.preload["Data.TradeSiteStats"] = function() return {} end -- solo sirve para buscar en la pagina de comercio

---------------------------------------------------------------- API grafica vacia
local nada = function() end
for _, n in ipairs({ "RenderInit", "SetClearColor", "SetDrawLayer", "GetDrawLayer", "SetViewport", "SetBlendMode", "SetDrawColor", "GetDrawColor",
	"SetDPIScaleOverridePercent", "DrawImage", "DrawImageQuad", "DrawString", "SetWindowTitle", "SetCursorPos", "ShowCursor", "IsKeyDown", "Copy", "Paste",
	"MakeDir", "RemoveDir", "SetWorkDir", "AbortSubScript", "IsSubScriptRunning", "ConPrintTable", "ConExecute", "ConClear", "SpawnProcess", "OpenURL",
	"SetProfiling", "TakeScreenshot", "Restart", "Exit", "SetForeground", "NewFileSearch", "GetCloudProvider", "NewArtHandle" }) do _G[n] = nada end
function GetScreenSize() return 1920, 1080 end
function GetVirtualScreenSize() return 1920, 1080 end
function GetScreenScale() return 1 end
function GetDPIScaleOverridePercent() return 0 end
function DrawStringWidth() return 1 end
function DrawStringCursorIndex() return 0 end
function GetCursorPos() return 0, 0 end
function GetAsyncCount() return 0 end
function StripEscapes(t) return (t:gsub("%^%d", ""):gsub("%^x%x%x%x%x%x%x", "")) end
function Deflate() return "" end
function Inflate() return "" end
function GetTime() return os.clock() * 1000 end
-- Igual ruta de script y de ejecucion = modo portable: ajustes junto al programa.
function GetScriptPath() return "." end
function GetRuntimePath() return "." end
function GetUserPath() return "." end
function GetWorkDir() return "." end
local img = {}
img.__index = img
function img:Load() self.ok = true end
function img:Unload() self.ok = false end
function img:IsValid() return self.ok end
function img:IsLoading() return false end
function img:SetLoadingPriority() end
function img:ImageSize() return 1, 1 end
function img:LoadArtRectangle() end
function img:LoadArtArcBand() end
function NewImageHandle() return setmetatable({}, img) end
local callbacks, objeto = {}, nil
function SetCallback(n, f) callbacks[n] = f end
function GetCallback(n) return callbacks[n] end
function SetMainObject(o) objeto = o end
function PCall(f, ...)
	local r = { pcall(f, ...) }
	if r[1] then return nil, unpack(r, 2, table.maxn(r)) end
	return tostring(r[2])
end
function LoadModule(n, ...)
	local f, e = loadfile(n:match("%.lua") and n or n .. ".lua")
	if not f then error("LoadModule " .. n .. ": " .. tostring(e)) end
	limpiar(12)
	return f(...)
end
function PLoadModule(n, ...)
	local f, e = loadfile(n:match("%.lua") and n or n .. ".lua")
	if not f then error("PLoadModule " .. n .. ": " .. tostring(e)) end
	return PCall(f, ...)
end
function ConPrintf(f, ...) local ok, s = pcall(string.format, f, ...) log(ok and s or tostring(f)) end

---------------------------------------------------------------- Subprocesos: se ejecutan en orden, aqui mismo
local cola, sig = {}, 0
local ULTIMA -- lo ultimo que se bajo
function LaunchSubScript(texto, _, _, ...)
	sig = sig + 1
	-- a la cuenta se le dice quien pregunta de verdad: este programa, por medio de Path of Building
	texto = texto:gsub('"Path of Building/([^"]*)"', '"Path of Building/%1 (poe2-assistant; +https://github.com/Naxs0/poe2-assistant)"')
	cola[#cola + 1] = { id = sig, texto = texto, n = select("#", ...), args = { ... } }
	return sig
end
local function bombear()
	local vueltas = 0
	while cola[1] and vueltas < 20 do
		vueltas = vueltas + 1
		local t = table.remove(cola, 1)
		local f, e = loadstring(t.texto)
		local r = f and { pcall(f, unpack(t.args, 1, t.n)) } or { false, e }
		if launch.subScripts[t.id] then
			if r[1] then ULTIMA = r[2] launch:OnSubFinished(t.id, unpack(r, 2, table.maxn(r)))
			else launch:OnSubError(t.id, tostring(r[2])) end
		end
	end
end

---------------------------------------------------------------- Arranque
dofile("Launch.lua")
launch.CheckForUpdate = nada -- las actualizaciones las maneja la aplicacion normal
launch:OnInit()
if launch.promptMsg then log(StripEscapes(launch.promptMsg)) launch.promptMsg = nil end -- unos ajustes danados no impiden empezar: solo falta la cuenta
launch.main:SetMode("BUILD", false, "Personaje") -- sin esto abre lo ultimo que viste en Path of Building, que puede ser pesado o ya no estar
local function cuadro() objeto:OnFrame() if launch.promptMsg then local m = launch.promptMsg launch.promptMsg = nil error(StripEscapes(m)) end end
cuadro()
local json = require("dkjson")
-- Path of Building pide renovar la sesion de la cuenta con cada build que abre, tambien al arrancar. Cada renovacion anula la
-- llave anterior, asi que la segunda la perdia: aqui se renueva una sola vez, en sesion().
common.classes.ImportTab.RefreshAuthStatus = nada
for i = #cola, 1, -1 do launch.subScripts[cola[i].id] = nil cola[i] = nil end
local build = launch.main.modes["BUILD"]
local PANEL -- esta orden la pide el panel web: lleva cuentas que solo el muestra, y son las que mas tardan
local IGUAL -- tu ultima lectura de la cuenta, mientras nada mas haya cambiado aqui a tu personaje
local AT = { [1] = "Str", [2] = "Dex", [3] = "Int" }

local function leer(ruta) local f = io.open(ruta, "rb") if not f then return end local s = f:read("*a") f:close() return s end
local function escribir(ruta, s) local f = assert(io.open(ruta, "wb")) f:write(s) f:close() end
local guia
local function cargarGuia()
	local t = leer("../datos/guia.json") -- quien empieza aun no tiene ninguna, y el motor hace falta para leer la primera
	guia = t and json.decode(t) or { etapas = { { desde = 1, pasivos = {}, habilidades = {}, atributos = {} } } }
end
cargarGuia()
local estado = { origen = "ninguno" }

local function num(v) v = tonumber(v) or 0 if v ~= v or v == math.huge or v == -math.huge then return 0 end return v end
local function limpio(s) return (StripEscapes(tostring(s or "")):gsub("%[([^%]|]+)|([^%]]+)%]", "%2"):gsub("%[([^%]]+)%]", "%1")) end

---------------------------------------------------------------- Calculo
-- Algunos nodos cambian segun la clase (Flow Like Water es Nimble Hands para la Sombra) y el juego los dibuja asi: Path of
-- Building ya lo aplica en build.spec.nodes. Ojo: el registro del juego los escribe con el nombre general, no con el de tu clase.
local function nuevaBuild(nombre, xml)
	if GlobalCache and GlobalCache.cachedData then wipeGlobalCache() end
	launch.main:SetMode("BUILD", false, nombre, xml)
	build.treeTab.compareSpec = build.spec -- si no, queda viva la copia del arbol de la build anterior
	limpiar(10)
	cuadro()
end
local function recalcular()
	build.buildFlag = true
	cuadro()
end
-- En campana los enemigos normales no tienen resistencias de jefe final; con el valor por defecto
-- de Path of Building la penetracion saldria muy inflada.
local acto = 1
local function enemigo()
	local v = (build.characterLevel or 1) < 65 and "None" or "Pinnacle"
	build.configTab.input.enemyIsBoss = v
	-- Cada acto superado quita 10% de resistencias; al terminar la campana son 60%.
	build.configTab.input.resistancePenalty = (build.characterLevel or 1) >= 65 and -60 or -10 * math.max(0, math.min(6, (acto or 1) - 1))
	build.configTab:UpdateControls()
	build.configTab:BuildModList()
	return v
end
local function esNotable(n) return n.type == "Notable" or n.type == "Keystone" end
local function nombreHabilidad(g)
	for _, gem in ipairs(g.gemList or {}) do
		local ge = gem.grantedEffect or (gem.gemData and gem.gemData.grantedEffect)
		if gem.enabled and ge and not ge.support then return gem.nameSpec ~= "" and gem.nameSpec or ge.name end
	end
end
-- DPS del personaje mas el de sus esbirros.
local function dpsDe(o) return num(o.CombinedDPS) + num(o.Minion and o.Minion.CombinedDPS) end
local function elegirPrincipal(pref)
	local lista = build.skillsTab.socketGroupList
	for _, quiero in ipairs(pref and { pref } or guia.principales or {}) do
		for i, g in ipairs(lista) do
			if g.enabled and nombreHabilidad(g) == quiero then build.mainSocketGroup = i recalcular() return end
		end
	end
	local mejor, cual = -1, 1
	for i, g in ipairs(lista) do
		if g.enabled and nombreHabilidad(g) then
			build.mainSocketGroup = i
			recalcular()
			local d = dpsDe(build.calcsTab.mainOutput)
			if d > mejor then mejor, cual = d, i end
		end
	end
	build.mainSocketGroup = cual
	recalcular()
end

local function pct(a, b) if num(b) == 0 then return 0 end return (num(a) - num(b)) / num(b) * 100 end
local function ganancia(nodos)
	local calc, base = build.calcsTab:GetMiscCalculator()
	local set = {}
	for _, n in ipairs(nodos) do set[n] = true end
	local o = calc({ addNodes = set }, false, nil, false)
	limpiar(25)
	return pct(dpsDe(o), dpsDe(base)), pct(o.TotalEHP, base.TotalEHP)
end
local function camino(n)
	local t = {}
	for _, p in ipairs(n.path or {}) do if not p.alloc then t[#t + 1] = p end end
	return t
end
local function etapaN()
	local lvl, n = build.characterLevel or 1, 1
	for i, e in ipairs(guia.etapas) do if lvl >= (e.desde or 1) then n = i end end
	return n
end
local function etapa() return guia.etapas[etapaN()] end
local function idsDe(nodos) local t = {} for i, n in ipairs(nodos) do t[i] = n.id end return t end

-- Los puntos de la guia en un orden que se pueda poner: siempre uno pegado a lo que ya tienes.
-- Las guias hechas solo en Path of Building no traen orden; las que si, lo conservan (se elige el primero de la lista que toque).
local function enOrden(lista)
	local nodos, tengo, quedan, r = build.spec.nodes, {}, {}, {}
	for id, n in pairs(nodos) do if n.alloc then tengo[id] = true end end
	for _, id in ipairs(lista) do
		local n = nodos[id]
		if n and not n.alloc and not n.ascendancyName then quedan[#quedan + 1] = n else r[#r + 1] = id end
	end
	while #quedan > 0 do
		local k
		for i, n in ipairs(quedan) do
			for _, o in ipairs(n.linked or {}) do if tengo[o.id] and not o.ascendancyName then k = i break end end
			if k then break end
		end
		k = k or 1 -- suelto del resto: queda en su lugar
		local n = table.remove(quedan, k)
		tengo[n.id] = true
		r[#r + 1] = n.id
	end
	return r
end

local function siguientesGuia()
	local nodos, e = build.spec.nodes, etapa()
	local pasos, asc, tramo, via, faltan, hechos = {}, {}, {}, {}, 0, 0
	for _, id in ipairs(enOrden(e.pasivos)) do
		local n = nodos[id]
		if n and n.alloc then hechos = hechos + 1
		elseif n then
			if n.ascendancyName then
				asc[#asc + 1] = { id = n.id, nombre = n.dn, stats = n.sd, notable = esNotable(n) }
			else
				faltan = faltan + 1
				if #pasos < 6 then
					tramo[#tramo + 1] = n
					if esNotable(n) then
						local d, v
						if PANEL then d, v = ganancia(tramo) end
						pasos[#pasos + 1] = { id = n.id, nombre = n.dn, puntos = #tramo, via = via, dps = d, ehp = v, stats = n.sd, ids = idsDe(tramo) }
						tramo, via = {}, {}
					elseif via[#via] ~= n.dn then via[#via + 1] = n.dn end
				end
			end
		end
	end
	if #tramo > 0 and #pasos < 6 then
		local n = tramo[#tramo]
		local d, v
		if PANEL then d, v = ganancia(tramo) end
		pasos[#pasos + 1] = { id = n.id, nombre = n.dn, puntos = #tramo, via = via, dps = d, ehp = v, stats = n.sd, ids = idsDe(tramo) }
	end
	return { etapa = e.nombre, pasos = pasos, ascendencia = asc, faltan = faltan, hechos = hechos, total = hechos + faltan + #asc }
end

local function mejoresPorDano()
	local cand = {}
	for _, n in pairs(build.spec.nodes) do
		if not n.alloc and esNotable(n) and not n.ascendancyName and n.path and n.pathDist and n.pathDist <= 6 then
			local c = camino(n)
			if #c > 0 then
				local d, v = ganancia(c)
				local via, ant = {}, nil
				for _, p in ipairs(c) do if p ~= n and p.dn ~= ant then via[#via + 1] = p.dn ant = p.dn end end
				cand[#cand + 1] = { id = n.id, nombre = n.dn, puntos = #c, via = via, dps = d, ehp = v, stats = n.sd, ids = idsDe(c) }
			end
		end
	end
	local function top(clave)
		table.sort(cand, function(a, b)
			local x, y = a[clave] / a.puntos, b[clave] / b.puntos
			if x ~= y then return x > y end
			return a.id < b.id
		end)
		local t = {}
		for i = 1, math.min(6, #cand) do if cand[i][clave] > 0.05 then t[#t + 1] = cand[i] end end
		return t
	end
	return { dano = top("dps"), vida = top("ehp") }
end

local RANURAS = { "Weapon 1", "Weapon 2", "Helmet", "Body Armour", "Gloves", "Boots", "Amulet", "Ring 1", "Ring 2", "Belt", "Flask 1", "Flask 2", "Charm 1", "Charm 2", "Charm 3" }
local function equipo()
	local t = {}
	for _, r in ipairs(RANURAS) do
		local s = build.itemsTab.slots[r]
		local it = s and build.itemsTab.items[s.selItemId]
		local e = { ranura = r }
		if it then
			e.nombre, e.base, e.rareza, e.nivel = it.title or it.name, it.baseName, it.rarity, it.itemLevel
			e.mods = {}
			for _, l in ipairs({ it.runeModLines or {}, it.implicitModLines or {}, it.explicitModLines or {} }) do
				for _, m in ipairs(l) do
					local ok, txt = pcall(itemLib.formatModLine, m)
					txt = limpio((ok and txt) or m.line)
					if txt ~= "" then e.mods[#e.mods + 1] = txt end
				end
			end
		end
		t[#t + 1] = e
	end
	return t
end

-- Que atributo elegir en cada nodo "Atributo" (1 fuerza, 2 destreza, 3 inteligencia).
-- "luego" es lo que pide una etapa posterior cuando la actual no lo fija.
NOMBRE_AT = { Strength = 1, Dexterity = 2, Intelligence = 3 }
local function atributos()
	local pide, luego, tengo = {}, {}, {}
	for k = etapaN(), #guia.etapas do
		local e, i = guia.etapas[k], k - etapaN() + 1
		for id, v in pairs(e.atributos or {}) do
			local n = build.spec.nodes[tonumber(id)]
			if n and n.isAttribute and not pide[id] and not luego[id] then (i == 1 and pide or luego)[id] = v + 1 end
		end
	end
	for id, n in pairs(build.spec.allocNodes) do
		if n.isAttribute then
			local o = build.spec.hashOverrides[id]
			tengo[tostring(id)] = NOMBRE_AT[o and o.dn or n.dn] or 0
		end
	end
	return pide, luego, tengo
end

local function habilidades()
	local mias, t = {}, {}
	for i, g in ipairs(build.skillsTab.socketGroupList) do
		local nombre = nombreHabilidad(g)
		if nombre then
			local h = { indice = i, nombre = nombre, activa = i == build.mainSocketGroup, gemas = {} }
			for _, gem in ipairs(g.gemList) do
				local ge = gem.grantedEffect or (gem.gemData and gem.gemData.grantedEffect)
				h.gemas[#h.gemas + 1] = { nombre = gem.nameSpec, nivel = gem.level, calidad = gem.quality, soporte = ge and ge.support or false }
			end
			mias[nombre] = mias[nombre] or h
			t[#t + 1] = h
		end
	end
	local lvl, paso = build.characterLevel or 1, nil
	local e = etapa()
	for _, p in ipairs(e.habilidades) do if not paso or lvl >= p.desde then paso = p end end
	local objetivo = {}
	for _, s in ipairs(paso and paso.grupos or {}) do
		local g = {}
		for _, id in ipairs(s) do
			local v = data.gemsByGameId[id]
			local gd = v and v[next(v)]
			g[#g + 1] = { nombre = gd and gd.name or (id:match("([^/]+)$"):gsub("^%a-Gem", ""):gsub("(%l)(%u)", "%1 %2")) }
		end
		local tengo = mias[g[1].nombre]
		local set = {}
		for _, x in ipairs(tengo and tengo.gemas or {}) do set[x.nombre] = true end
		for _, x in ipairs(g) do x.tengo = set[x.nombre] or false end
		objetivo[#objetivo + 1] = { nombre = g[1].nombre, tengo = tengo ~= nil, gemas = g }
	end
	return t, { paso = paso and paso.nombre, grupos = objetivo }
end

local CAMPOS = { "CombinedDPS", "TotalDPS", "AverageDamage", "Speed", "PreEffectiveCritChance", "CritMultiplier", "HitChance", "Life", "LifeUnreserved", "Mana", "ManaUnreserved",
	"ManaCost", "EnergyShield", "Spirit", "SpiritUnreserved", "Evasion", "EvadeChance", "DeflectionRating", "DeflectChance", "Armour", "TotalEHP", "FireResist", "ColdResist",
	"LightningResist", "ChaosResist", "FireResistTotal", "ColdResistTotal", "LightningResistTotal", "ChaosResistTotal", "EffectiveMovementSpeedMod",
	"PhysicalMaximumHitTaken", "FireMaximumHitTaken", "ColdMaximumHitTaken", "LightningMaximumHitTaken", "ChaosMaximumHitTaken", "LifeRegenRecovery", "ManaRegenRecovery",
	"Str", "Dex", "Int", "ReqStr", "ReqDex", "ReqInt" }
local function foto(soloStats)
	local o, spec = build.calcsTab.mainOutput, build.spec
	local s = {}
	for _, c in ipairs(CAMPOS) do s[c] = num(o[c]) end
	s.CombinedDPS = dpsDe(o)
	local puntos, asc, _, _, w1, w2, w3 = spec:CountAllocNodes()
	local sets = { w1 or 0, w2 or 0, w3 or 0 } -- un punto de set de armas se gasta una vez y pone un nodo en cada set
	local mias, objetivo = habilidades()
	local pideAt, luegoAt, tengoAt = atributos()
	local alloc, fuera, enGuia = {}, {}, {}
	for _, id in ipairs(etapa().pasivos) do enGuia[id] = true end
	for id, n in pairs(spec.allocNodes) do
		if n.type ~= "ClassStart" and n.type ~= "AscendClassStart" then
			alloc[#alloc + 1] = id
			if not enGuia[id] then fuera[#fuera + 1] = id end
		end
	end
	local r = {
		origen = estado.origen, personaje = estado.personaje, liga = estado.liga, importado = estado.importado,
		nivel = build.characterLevel, clase = spec.curClassName, ascendencia = spec.curAscendClassName,
		acto = acto, penalizacion = build.configTab.input.resistancePenalty, puntos = puntos, gastados = puntos - sets[1] - sets[2] - sets[3] + math.max(sets[1], sets[2], sets[3]), puntosAsc = asc, enemigo = build.configTab.input.enemyIsBoss, stats = s, asignados = alloc, fueraDeGuia = #fuera,
		equipo = equipo(), habilidades = mias, objetivoGemas = objetivo, guiaIds = etapa().pasivos, atributosGuia = pideAt, atributosLuego = luegoAt, misAtributos = tengoAt, equipoGuia = etapa().equipo,
	}
	if not soloStats then
		r.guia = siguientesGuia()
		r.mejores = PANEL and mejoresPorDano() or nil
	end
	return r
end

---------------------------------------------------------------- Ordenes
local O = {}

-- Personaje de muestra hecho con la propia guia: hasta la primera lectura de la cuenta, el motor necesita uno.
function O.ejemplo(p)
	nuevaBuild("Ejemplo")
	local e = guia.etapas[1]
	local lista = {}
	for i = 1, math.min(p.puntos or 36, #e.pasivos) do lista[i] = e.pasivos[i] end
	build.spec:ImportFromNodeList(guia.ascendencia or "Deadeye", nil, nil, 0, lista, {}, {}, {}, latestTreeVersion)
	for _, id in ipairs(lista) do
		local n = build.spec.nodes[id]
		if n and n.isAttribute then
			build.spec:SwitchAttributeNode(id, (e.atributos[tostring(id)] or 1) + 1)
			if build.spec.hashOverrides[id] then build.spec:ReplaceNode(n, build.spec.hashOverrides[id]) end
		end
	end
	build.spec:BuildAllDependsAndPaths()
	local objetos = {
		"Rarity: RARE\nEjemplo Arco\nDualstring Bow\nItem Level: 32\nImplicits: 0\nAdds 8 to 15 Physical Damage\n60% increased Physical Damage\nAdds 9 to 16 Cold Damage",
		"Rarity: RARE\nEjemplo Carcaj\nTwo-Point Quiver\nItem Level: 32\nImplicits: 0\nAdds 4 to 7 Cold Damage to Attacks\n+35 to maximum Life",
		"Rarity: RARE\nEjemplo Pechera\nStudded Vest\nItem Level: 32\nImplicits: 0\n45% increased Evasion Rating\n+55 to maximum Life\n+22% to Fire Resistance",
		"Rarity: RARE\nEjemplo Botas\nStudded Boots\nItem Level: 32\nImplicits: 0\n15% increased Movement Speed\n+30 to maximum Life\n+20% to Cold Resistance",
		"Rarity: RARE\nEjemplo Guantes\nSectioned Bracers\nItem Level: 32\nImplicits: 0\n+30 to maximum Life\nAdds 4 to 8 Cold Damage to Attacks",
	}
	if (guia.ascendencia or "Deadeye") ~= "Deadeye" then objetos = {} end
	for _, raw in ipairs(objetos) do
		local it = new("Item"):Item(raw)
		if it.base then it:BuildModList() build.itemsTab:AddItem(it, false) end
	end
	build.itemsTab:PopulateSlots()
	local paso = e.habilidades[math.min(4, #e.habilidades)]
	for _, ids in ipairs(paso and paso.grupos or {}) do
		local g = { label = "", enabled = true, mainActiveSkill = 1, gemList = {} }
		for _, id in ipairs(ids) do
			local v = data.gemsByGameId[id]
			local gd = v and v[next(v)]
			if gd then
				local soporte = gd.grantedEffect and gd.grantedEffect.support
				g.gemList[#g.gemList + 1] = { gemId = gd.id, nameSpec = gd.name, skillId = gd.grantedEffectId, level = soporte and 1 or 8, quality = 0, count = 1, enabled = true, enableGlobal1 = true, enableGlobal2 = true, corruptLevel = 0 }
			end
		end
		build.skillsTab:ProcessSocketGroup(g)
		table.insert(build.skillsTab.socketGroupList, g)
	end
	build.characterLevelAutoMode = false
	build.characterLevel = p.nivel or 32
	enemigo()
	estado = { origen = "ejemplo", personaje = "Ejemplo" }
	elegirPrincipal()
	return foto()
end

local function ajustes()
	-- Lee la sesion que guardo la aplicacion Path of Building al iniciar sesion.
	local xml = require("xml").LoadXMLFile(launch.main.userPath .. "Settings.xml")
	for _, n in ipairs(xml and xml[1] or {}) do
		if type(n) == "table" and n.elem == "Accounts" then return n.attrib end
	end
	return {}
end
function O.sesion() return { conectado = (ajustes().lastToken or "nil") ~= "nil" and ajustes().lastToken ~= "" } end

-- La llave dura 10 horas y se renueva sola, hasta 7 dias despues de iniciar sesion: ahi hay que iniciarla otra vez.
local LLAVE, VENCIDA -- la ultima que renovo este motor, y la que la cuenta ya no acepta
local function sesion()
	local a = ajustes()
	if (a.lastToken or "nil") == "nil" or a.lastToken == "" then return nil, "sin_sesion" end
	a.tokenExpiry = tonumber(a.tokenExpiry) or 0
	local s = a
	if LLAVE and LLAVE.tokenExpiry > a.tokenExpiry then s = LLAVE end -- una ventana de Path of Building abierta guardo la anterior
	if s.lastRefreshToken == VENCIDA then return nil, "sin_sesion" end
	if s.tokenExpiry < os.time() + 60 then
		local r, e
		launch:DownloadPage("https://www.pathofexile.com/oauth/token", function(x, error) r, e = x.body, error end,
			{ body = "client_id=pob&grant_type=refresh_token&refresh_token=" .. tostring(s.lastRefreshToken) })
		bombear()
		local n = not e and json.decode(r)
		if not n or not n.access_token then
			-- 400 y 401: esa sesion se acabo. Cualquier otra cosa es pasajera (sin internet, por ejemplo) y la sesion sigue guardada
			if not tostring(e):match("40[01]$") then return nil, "no pude renovar la sesion: " .. tostring(e) end
			VENCIDA = s.lastRefreshToken
			return nil, "sin_sesion"
		end
		s = { lastToken = n.access_token, lastRefreshToken = n.refresh_token, tokenExpiry = os.time() + n.expires_in }
		LLAVE = s
	end
	if s ~= a then -- se guarda en el acto, sin tocar tus otras opciones de Path of Building
		local ruta = launch.main.userPath .. "Settings.xml"
		local t = leer(ruta)
		for _, k in ipairs({ "lastToken", "lastRefreshToken", "tokenExpiry" }) do t = t:gsub("( " .. k .. '=")[^"]*', function(x) return x .. s[k] end) end
		escribir(ruta, t)
	end
	return s
end

-- Cuanto deja leer la cuenta y cuanto se ha leido: ella lo dice en cada respuesta. Se recuerda entre lecturas para esperar lo justo,
-- antes de que tenga que frenarnos (eso son 5 minutos sin saber que llevas puesto).
local LIMITE
local function recordarLimite(api)
	if not LIMITE then
		LIMITE = api.rateLimiter
		setmetatable(LIMITE.pendingRequests, { __index = function(t, k) t[k] = {} return t[k] end }) -- por si la cuenta le cambia el nombre
	end
	api.rateLimiter = LIMITE
end
local function anotarLimite()
	for _, regla in pairs(LIMITE.policies["character-request-limit-poe2"] or {}) do
		for s, l in pairs(regla.limits) do log(("Lecturas de la cuenta: %d de %d en %d s"):format(regla.state[s].request, l.request, s)) end
	end
end

local function estadoImportacion()
	local s = build.importTab.charImportStatus
	if type(s) == "function" then s = s() end
	return limpio(s)
end
function O.importar(p)
	local a, error = sesion()
	if not a then return { error = error } end
	local m, it = launch.main, build.importTab
	m.lastToken, m.lastRefreshToken, m.tokenExpiry = a.lastToken, a.lastRefreshToken, a.tokenExpiry
	m.api = new("PoEAPI"):PoEAPI(a.lastToken, a.lastRefreshToken, a.tokenExpiry)
	recordarLimite(m.api)
	-- la lista de tus personajes casi no cambia: se reusa media hora, y cada lectura gasta una sola consulta a la cuenta
	local nombre = (p.nombre or ""):lower()
	if LISTA_PJ and os.time() - LISTA_PJ.hora < 1800 and LISTA_PJ.tiene[nombre] then
		it.lastCharList, it.charImportMode = LISTA_PJ.lista, "SELECTCHAR"
	else
		it:DownloadCharacterList()
		bombear()
		if it.charImportMode == "SELECTCHAR" and it.lastCharList then
			local tiene = {}
			for _, c in ipairs(it.lastCharList) do tiene[(c.name or ""):lower()] = true end
			LISTA_PJ = { hora = os.time(), lista = it.lastCharList, tiene = tiene }
		end
	end
	if it.charImportMode ~= "SELECTCHAR" then return { error = it.charImportMode == "AUTHENTICATION" and "sin_sesion" or estadoImportacion() } end
	it:BuildCharacterList(nil)
	local lista, mejor, indice = {}, nil, nil
	for i, c in ipairs(it.controls.charSelect.list) do
		lista[i] = { nombre = c.char.name, clase = c.char.class, nivel = c.char.level, liga = c.char.league }
		if p.nombre and c.char.name:lower() == p.nombre:lower() then mejor = i end
		if not indice and (c.char.class == guia.ascendencia or c.char.class == guia.clase) then indice = i end
	end
	it.controls.charSelect.selIndex = mejor or indice or 1
	local pj = it.controls.charSelect.list[it.controls.charSelect.selIndex].char
	local info = { nombre = pj.name, liga = pj.league }
	local listo, texto
	it:DownloadCharacter(function(d) listo, texto = d, ULTIMA end)
	bombear()
	anotarLimite()
	if not listo then return { error = estadoImportacion(), personajes = lista } end
	local sitio = {} -- los huecos libres para soportes de cada habilidad: Path of Building no los guarda
	for _, s in ipairs(listo.skills or {}) do
		if s.sockets and s.typeLine and not sitio[s.typeLine] then sitio[s.typeLine] = math.max(0, #s.sockets - #(s.socketedItems or {})) end
	end
	estado = { origen = "cuenta", personaje = info.nombre, liga = info.liga, importado = os.time(), sitio = sitio }
	-- casi siempre llevas lo mismo que hace un rato: rearmar a tu personaje tarda, y mientras tanto no se contesta. La experiencia y las cargas de los frascos no cuentan
	local firma = texto:gsub('"experience":%d+', ""):gsub('(Currently has {0} [^"]*","values":%[%[")%d+', "%1")
	if IGUAL and IGUAL.firma == firma and IGUAL.acto == acto and not p.habilidad and not PANEL then
		escribir("../datos/personaje.json", json.encode(estado))
		IGUAL.foto.importado, IGUAL.foto.personajes = estado.importado, lista
		return IGUAL.foto
	end
	IGUAL = nil
	nuevaBuild(info.nombre)
	local bien, fallo = pcall(function()
		build.importTab:ImportPassiveTreeAndJewels(listo)
		build.importTab:ImportItemsAndSkills(listo)
	end)
	if not bien then O.restaurar() return { error = tostring(fallo), personajes = lista } end -- sigue valiendo tu ultima lectura
	build.characterLevelAutoMode = false
	build.characterLevel = listo.level or build.characterLevel
	enemigo()
	elegirPrincipal(p.habilidad)
	local xml = build:SaveDB("panel")
	if xml then
		escribir("../datos/personaje.xml", xml)
		escribir("../datos/personaje.json", json.encode(estado))
	end
	local f = foto()
	f.personajes = lista
	IGUAL = { firma = firma, acto = acto, foto = f }
	return f
end
function O.restaurar(p)
	local xml, e = leer("../datos/personaje.xml"), leer("../datos/personaje.json")
	if not xml or not e then return O.ejemplo({ nivel = p and p.nivel }) end -- nunca se leyo tu cuenta: el asistente lo sabe por "origen" y no contesta con esto
	nuevaBuild("Personaje", xml)
	estado = json.decode(e)
	enemigo()
	recalcular()
	return foto()
end
function O.principal(p)
	if build.skillsTab.socketGroupList[p.indice] then build.mainSocketGroup = p.indice recalcular() end
	return foto()
end
local function nombreGema(id)
	local v = data.gemsByGameId[id]
	local gd = v and v[next(v)]
	return gd
end
-- Todas las gemas que se pueden tallar: grado, si es soporte y si usa espiritu.
function O.catalogo()
	local t = {}
	for _, v in pairs(data.gemsByGameId) do
		for _, gd in pairs(v) do
			local ge = gd.grantedEffect
			-- algunas comparten nombre con el efecto de un objeto unico (grado 0): vale la que se talla
			if ge and gd.name and (not t[gd.name] or (gd.Tier or 0) > t[gd.name][1]) then
				local l = ge.levels and (ge.levels[1] or ge.levels[gd.Tier or 1])
				t[gd.name] = { gd.Tier or 0, ge.support and true or false, (l and num(l.spiritReservationFlat) > 0) or false }
			end
		end
	end
	return t
end
-- Gemas de habilidad para ir subiendo cuando la guia aun no tiene ninguna de ese grado (guias de nivel alto):
-- las que usan tu arma y mas se parecen a las habilidades de la guia. [{ nombre, grado, por }]
local NO_CUENTA = { grants_active_skill = true, repeatable = true, dexterity = true, strength = true, intelligence = true, duration = true }
function paraEmpezar(pasos, equipadas, mias)
	local enGuia, tags, armas, ejemplo, llevo = {}, {}, {}, {}, {}
	for _, a in ipairs((guia.perfil or {}).armas or {}) do armas[(a:gsub("s$", ""))] = true end
	for _, a in ipairs(equipadas) do llevo[a] = true end
	for _, p in ipairs(pasos) do
		for _, ids in ipairs(p.grupos) do
			local gd = nombreGema(ids[1])
			if gd and gd.grantedEffect and not gd.grantedEffect.support then
				enGuia[gd.name] = true
				for a in (gd.weaponRequirements or ""):gmatch("[^,]+") do armas[a:match("^%s*(.-)%s*$")] = true end
				for t in pairs(gd.tags or {}) do if not NO_CUENTA[t] then tags[t] = (tags[t] or 0) + #ids ejemplo[t] = ejemplo[t] or gd.name end end
			end
		end
	end
	-- si ya llevas una habilidad propia para ir subiendo, no hace falta otra
	for nombre, x in pairs(mias) do
		local t = x.gd.tags or {}
		if not enGuia[nombre] and (t.attack or t.spell) and not t.persistent then return {} end
	end
	local cand, visto = {}, {}
	for _, v in pairs(data.gemsByGameId) do
		for _, gd in pairs(v) do
			local ge = gd.grantedEffect
			local l = ge and ge.levels and (ge.levels[1] or ge.levels[gd.Tier or 1])
			if ge and gd.name and not visto[gd.name] and not ge.support and (gd.Tier or 0) >= 1 and (gd.Tier or 0) <= 5 and not enGuia[gd.name] and not mias[gd.name]
				and not (l and num(l.spiritReservationFlat) > 0) and gd.tags and gd.tags.grants_active_skill and not gd.tags.persistent then
				visto[gd.name] = true
				-- con que arma se usa: la que llevas ahora o la de la guia
				local req, ahora, guiaSi = gd.weaponRequirements, false, false
				if not req then ahora = not (gd.tags.trap and not llevo.Trap) and not gd.tags.shapeshift
				else
					for a in req:gmatch("[^,]+") do
						a = a:match("^%s*(.-)%s*$")
						if llevo[a] or (a == "Any Martial Weapon" and next(llevo) and not llevo.Trap) then ahora = true end
						if armas[a] then guiaSi = true end
					end
				end
				if ahora or guiaSi then
					local s, mejor, por = 0, 0, nil
					for t in pairs(gd.tags) do
						if tags[t] then s = s + tags[t] if tags[t] > mejor or tags[t] == mejor and ejemplo[t] < por then mejor, por = tags[t], ejemplo[t] end end
					end
					if gd.tags.trap and llevo.Trap then s = s * 1.5 + 4 end
					if req and guiaSi then s = s * 1.3 + 2 end
					cand[#cand + 1] = { nombre = gd.name, grado = gd.Tier, puntos = s, ahora = ahora, conGuia = guiaSi, por = por }
				end
			end
		end
	end
	table.sort(cand, function(a, b)
		if a.ahora ~= b.ahora then return a.ahora end -- primero lo que puedes usar ya
		if a.puntos ~= b.puntos then return a.puntos > b.puntos end
		return a.nombre < b.nombre
	end)
	local r = {}
	for i = 1, math.min(12, #cand) do r[i] = cand[i] end
	return r
end
-- El punto de ascendencia que da esa habilidad, o nil si no la da ninguno: { id, nombre, asc }
local daPunto
local function puntoQueDa(habilidad)
	if not daPunto then
		daPunto = {}
		for _, n in pairs(launch.main:LoadTree(latestTreeVersion).nodes) do
			for _, l in ipairs(n.ascendancyName and n.sd or {}) do
				local h = l:match("^Grants Skill: (.+)$")
				if h then daPunto[h] = { id = n.id, nombre = n.dn, asc = n.ascendancyName } end
			end
		end
	end
	return daPunto[habilidad]
end
-- Compara las gemas puestas con las del paso actual de la guia y dice que se puede usar ya y que no.
function O.gemas(p)
	local lvl = math.max(build.characterLevel or 1, p.nivel or 1)
	local s = build.calcsTab.mainOutput
	local tienes = { Str = num(s.Str), Dex = num(s.Dex), Int = num(s.Int) }
	local libre = num(s.SpiritUnreserved)
	-- pasos de la guia en orden, para saber el actual y los que vienen
	local pasos, act = {}, 1
	for k = etapaN(), #guia.etapas do
		for _, h in ipairs(guia.etapas[k].habilidades or {}) do pasos[#pasos + 1] = { desde = k == etapaN() and h.desde or math.max(h.desde, guia.etapas[k].desde or 1), grupos = h.grupos, niveles = h.niveles } end
	end
	if not pasos[1] then return { nivel = lvl, guia = {}, sobran = {} } end
	for i, h in ipairs(pasos) do if lvl >= h.desde then act = i end end
	local armas = {}
	for _, r in ipairs({ "Weapon 1", "Weapon 1 Swap" }) do
		local sl = build.itemsTab.slots[r]
		local it = sl and build.itemsTab.items[sl.selItemId]
		if it and it.base then armas[#armas + 1] = it.base.type end
	end
	-- nivel de gema mas alto que permiten tu nivel y tus atributos
	local function tope(gd, conAtributos)
		local mejor = 0
		for n = 1, gd.naturalMaxLevel or 20 do
			local l = gd.grantedEffect.levels[n]
			if not l or l.levelRequirement > lvl then break end
			local bien = true
			if conAtributos then
				for _, a in ipairs({ "Str", "Dex", "Int" }) do if calcLib.getGemStatRequirement(l.levelRequirement, gd["req" .. a] or 0, false) > tienes[a] then bien = false end end
			end
			if bien then mejor = n end
		end
		return mejor
	end
	local mias, dadas, orden = {}, {}, {} -- dadas: las que no se tallan y ya te da un punto de ascendencia o un objeto
	for _, g in ipairs(build.skillsTab.socketGroupList) do
		local x
		for _, gem in ipairs(g.gemList or {}) do
			local gd = gem.gemData
			if gd and gd.grantedEffect then
				if not gd.grantedEffect.support and not x then x = { gd = gd, nivel = gem.level, sop = {} }
				elseif x then x.sop[#x.sop + 1] = gd end
			end
		end
		if x and g.source then
			if (x.gd.Tier or 1) == 0 then x.dada = true dadas[x.gd.name] = dadas[x.gd.name] or x end
		elseif x and not mias[x.gd.name] then mias[x.gd.name] = x orden[#orden + 1] = x end
	end
	local r = { nivel = lvl, guia = {}, sobran = {}, atributos = tienes }
	for _, ids in ipairs(pasos[act].grupos) do -- niveles de gema que abre tu nivel: iguales para todas las habilidades
		local gd = nombreGema(ids[1])
		if gd and gd.grantedEffect and (gd.naturalMaxLevel or 0) >= 20 then
			r.gema = tope(gd, false)
			local l = gd.grantedEffect.levels[r.gema + 1]
			if l and r.gema < 20 then r.proxima = l.levelRequirement end
			r.recien = r.gema > 0 and gd.grantedEffect.levels[r.gema].levelRequirement == lvl
			break
		end
	end
	local otra = guia.complemento -- mientras subes de nivel, las gemas son de otra guia
	if otra and lvl < (otra.hasta or 0) then r.subiendo = { nombre = otra.nombre, hasta = otra.hasta } end
	local pide, enPaso = {}, {}
	for _, h in ipairs(pasos) do -- el golpe normal del arma no es una gema: hay guias que lo ponen
		local l = {}
		for _, ids in ipairs(h.grupos) do if not tostring(ids[1]):find("PlayerDefault") then l[#l + 1] = ids end end
		h.grupos = l
	end
	for _, ids in ipairs(pasos[act].grupos) do local gd = nombreGema(ids[1]) if gd then enPaso[gd.name] = true end end
	for _, m in ipairs(orden) do -- lo que sobra devolveria su espiritu al quitarlo
		local l = m.gd.grantedEffect.levels[m.nivel]
		if not enPaso[m.gd.name] and l and num(l.spiritReservationFlat) > 0 then libre = libre + l.spiritReservationFlat r.libera = true end
	end
	for _, ids in ipairs(pasos[act].grupos) do
		local gd = nombreGema(ids[1])
		local punto = gd and puntoQueDa(gd.name)
		if gd and gd.grantedEffect and not pide[gd.name] and not (punto and guia.ascendencia and punto.asc ~= guia.ascendencia) then -- lo que da la ascendencia de otra guia no es para ti
			pide[gd.name] = true
			-- linaje: las de asistencia que no se tallan, solo caen o se compran
			local x, m = { nombre = gd.name, faltan = {}, cambia = {}, quita = {}, linaje = {} }, mias[gd.name] or dadas[gd.name]
			local niveles, min = gd.grantedEffect.levels, math.max(1, gd.Tier or 1)
			if m then
				x.tengo, x.nivel, x.puestos = true, m.nivel, #m.sop
				x.sitio = (estado.sitio or {})[gd.name] -- nil: no se sabe
				local t, max = tope(gd, true), tope(gd, false)
				local fija = (pasos[act].niveles or {})[ids[1]]
				if fija and fija < max then x.fija, t, max = fija, math.min(t, fija), fija end
				if t > m.nivel and not m.dada then x.sube = t end
				if t < max and max > m.nivel and not m.dada then -- tu nivel da para mas, pero tus atributos no
					x.maximo, x.frena = max, {}
					for _, a in ipairs({ "Str", "Dex", "Int" }) do
						local q = calcLib.getGemStatRequirement(niveles[max].levelRequirement, gd["req" .. a] or 0, false)
						if q > tienes[a] then x.frena[a] = q end
					end
				end
				-- un soporte de la misma familia y grado igual o mayor vale como el de la guia
				local usado, huecos = {}, 0
				for i = 2, #ids do
					local q, hay, viejo, suplente = nombreGema(ids[i]), false, nil, false
					if q then
						local linaje = (q.Tier or 1) == 0
						for k, y in ipairs(m.sop) do
							if not usado[k] and (y.name == q.name or y.gemFamily and y.gemFamily == q.gemFamily) then
								usado[k] = true
								if y.name == q.name or (y.Tier or 1) == 0 or not linaje and (y.Tier or 1) >= (q.Tier or 1) then hay = true
								elseif linaje then suplente = true else viejo = y.name end
								break
							end
						end
						if viejo then x.cambia[#x.cambia + 1] = { viejo, q.name }
						elseif linaje and not hay then
							x.linaje[#x.linaje + 1] = q.name
							if not suplente then huecos = huecos + 1 end
						elseif not hay then x.faltan[#x.faltan + 1] = q.name end
					end
				end
				for k, y in ipairs(m.sop) do if not usado[k] then x.quita[#x.quita + 1] = y.name end end
				for _ = 1, huecos do table.remove(x.quita) end -- lo que llevas en el lugar de una de linaje no sobra
			else
				local l = niveles[min] or niveles[1]
				-- las que no se tallan: de donde salen
				x.punto = punto
				x.dada = (x.punto or ids[1]:find("Ascendancy")) and "ascendencia" or (gd.Tier or 1) == 0 and "objeto" or nil
				x.pideNivel = l and l.levelRequirement > lvl and l.levelRequirement or nil
				-- atributos que pide la gema mas baja que existe de esa habilidad
				x.pideAt = {}
				for _, a in ipairs({ "Str", "Dex", "Int" }) do
					local q = calcLib.getGemStatRequirement(l and l.levelRequirement or 1, gd["req" .. a] or 0, false)
					if q > tienes[a] then x.pideAt[a] = q end
				end
				x.hasta = tope(gd, true)
				local w = gd.grantedEffect.weaponTypes
				if w and #armas > 0 then
					x.arma, x.con = true, gd.weaponRequirements
					for _, a in ipairs(armas) do if w[a] then x.arma = nil end end
				end
				local esp = l and num(l.spiritReservationFlat) or 0
				if esp > 0 and not x.dada then
					x.espiritu = esp
					if not x.pideNivel and not next(x.pideAt) and not x.arma then
						if esp <= libre then libre = libre - esp else x.sinEspiritu, x.quedan = true, libre end
					end
				end
				for i = 2, #ids do
					local q = nombreGema(ids[i])
					local l = q and (q.Tier or 1) == 0 and x.linaje or x.faltan
					if q then l[#l + 1] = q.name end
				end
			end
			r.guia[#r.guia + 1] = x
		end
	end
	for _, m in ipairs(orden) do
		if not pide[m.gd.name] then
			local luego
			for i = act + 1, #pasos do
				for _, ids in ipairs(pasos[i].grupos) do
					local gd = nombreGema(ids[1])
					if gd and gd.name == m.gd.name then luego = luego or pasos[i].desde end
				end
			end
			r.sobran[#r.sobran + 1] = { nombre = m.gd.name, luego = luego }
		end
	end
	for i = act + 1, #pasos do -- el proximo paso que agrega habilidades
		local nuevas, vista = {}, {}
		for _, ids in ipairs(pasos[i].grupos) do
			local gd = nombreGema(ids[1])
			if gd and not pide[gd.name] and not mias[gd.name] and not dadas[gd.name] and not vista[gd.name] then vista[gd.name] = true nuevas[#nuevas + 1] = gd.name end
		end
		if nuevas[1] and pasos[i].desde > lvl then r.luego = { desde = pasos[i].desde, nuevas = nuevas } break end
	end
	r.inicio = paraEmpezar(pasos, armas, mias)
	return r
end
function O.cambiar_guia()
	cargarGuia()
	enemigo()
	elegirPrincipal()
	return foto()
end
-- Revisa una guia recien leida: clase, habilidad principal, puntos validos y nombres que apareceran.
function O.info_guia(p)
	local g, tree = p.guia, launch.main:LoadTree(latestTreeVersion)
	local r = { validos = 0, total = 0, nombres = {}, principales = {}, dano = {} }
	local asc = g.ascendencia_id and tree.internalAscendNameMap[g.ascendencia_id]
	if asc then r.ascendencia, r.clase = asc.ascendClass.name, asc.class.name end
	local ya = {}
	for _, e in ipairs(g.etapas) do
		for _, id in ipairs(e.pasivos) do
			local n = tree.nodes[id]
			r.total = r.total + 1
			if n then
				r.validos = r.validos + 1
				if n.dn and not ya[n.dn] then ya[n.dn] = true r.nombres[#r.nombres + 1] = n.dn end
				-- algunos nodos cambian de nombre segun la clase: tambien el que vera esta clase
				local o = n.options and (n.options[r.clase or ""] or n.options[r.ascendencia or ""])
				if o and o.name and not ya[o.name] then ya[o.name] = true r.nombres[#r.nombres + 1] = o.name end
			end
		end
	end
	-- habilidades activas que mas soportes llevan al final de la guia: son las de dano
	local ult = g.etapas[#g.etapas].habilidades
	local cuenta, orden, dano, viaje, gemas = {}, {}, {}, {}, {}
	for k = #g.etapas, 1, -1 do
		for _, h in ipairs(g.etapas[k].habilidades or {}) do
			for pos, ids in ipairs(h.grupos) do
				local gd = ids[1] and nombreGema(ids[1])
				if gd and not (gd.grantedEffect and gd.grantedEffect.support) then
					if not cuenta[gd.name] then cuenta[gd.name] = 0 orden[#orden + 1] = gd.name end
					local tipos = gd.grantedEffect and gd.grantedEffect.skillTypes or {}
					local ataca = tipos[SkillType.Attack] or tipos[SkillType.Damage] or tipos[SkillType.Minion] or tipos[SkillType.Spell]
					local aparte = tipos[SkillType.Persistent] and not tipos[SkillType.Minion] or tipos[SkillType.Mark] or tipos[SkillType.Buff] or tipos[SkillType.AppliesCurse]
					cuenta[gd.name] = cuenta[gd.name] + math.max(0.5, #ids * 2 - pos * 2.5) * (ataca and 1 or 0.3) * (aparte and 0.2 or 1) * (k == #g.etapas and 2 or 1)
					local pega = tipos[SkillType.Attack] or tipos[SkillType.Damage] or tipos[SkillType.DamageOverTime] or tipos[SkillType.DegenOnlySpellDamage] or tipos[SkillType.Minion]
					if pega and not aparte then (tipos[SkillType.Travel] and viaje or dano)[gd.name] = true end
					gemas[gd.name] = gd
				end
			end
		end
	end
	table.sort(orden, function(a, b) if cuenta[a] ~= cuenta[b] then return cuenta[a] > cuenta[b] end return a < b end)
	for i = 1, math.min(6, #orden) do r.principales[i] = orden[i] end
	-- con que hace dano: dice si dos guias son de la misma build. Los saltos solo cuentan si no hay otra cosa
	for _, n in ipairs(orden) do if (next(dano) and dano or viaje)[n] then r.dano[#r.dano + 1] = n end end
	-- y como lo hace, en milesimas: { attack = 210, melee = 180... }
	local suma, e = 0, {}
	for _, n in ipairs(r.dano) do
		for t in pairs(gemas[n].tags or {}) do if not NO_CUENTA[t] then e[t] = (e[t] or 0) + cuenta[n] suma = suma + cuenta[n] end end
	end
	r.estilo = {}
	for t, v in pairs(e) do r.estilo[t] = math.floor(1000 * v / suma + 0.5) end
	r.arma = r.dano[1] and gemas[r.dano[1]].weaponRequirements
	if not r.ascendencia and g.ascendencia then r.ascendencia, r.clase = g.ascendencia, g.clase end
	return r
end
-- Cuanto se parecen dos builds en como hacen dano: de 0 a 1000.
local function parecido(a, b)
	local n = 0
	for t, v in pairs(a) do n = n + math.min(v, b[t] or 0) end
	return n
end
-- De las guias que hay (p.paginas: "ice-shot-deadeye-build-guide"...), cuales vale la pena leer para completar esta: las que por su nombre parecen de la misma
-- build y, por si ninguna lo es, las de la misma clase que hacen dano de forma mas parecida.
function O.candidatas(p)
	local g, tree = p.guia, launch.main:LoadTree(latestTreeVersion)
	local function corto(n) return (tostring(n or ""):lower():gsub("[^a-z0-9]+", "-"):gsub("^%-+", ""):gsub("%-+$", "")) end
	local asc, clase, estilo, deLaClase = corto(g.ascendencia), corto(g.clase), O.info_guia({ guia = g }).estilo, {}
	deLaClase[clase] = true
	for _, c in pairs(tree.classes) do
		for _, a in pairs(c.name == g.clase and c.classes or {}) do
			local primera = tostring(a.name):match("^%a+") or ""
			if a.name ~= "None" then deLaClase[corto(a.name)] = true end
			if #primera >= 6 then deLaClase[corto(primera)] = true end
		end
	end
	local gemas = {}
	for _, v in pairs(data.gemsByGameId) do
		for _, gd in pairs(v) do
			if gd.grantedEffect and not gd.grantedEffect.support and gd.name then
				local n, e = 0, {}
				for t in pairs(gd.tags or {}) do if not NO_CUENTA[t] then n = n + 1 end end
				for t in pairs(gd.tags or {}) do if not NO_CUENTA[t] then e[t] = math.floor(1000 / n) end end
				gemas["-" .. corto(gd.name) .. "-"] = math.max(gemas["-" .. corto(gd.name) .. "-"] or 0, parecido(estilo, e))
			end
		end
	end
	local misma, otras = {}, {}
	for _, s in ipairs(p.paginas) do
		local t, n, mia = "-" .. s .. "-", 0, false
		if asc ~= "" and s:find(asc, 1, true) then n = 5 end
		if clase ~= "" and s:find(clase, 1, true) then n = n + 1 end
		if s:find("leveling", 1, true) then n = n + 1 end
		for _, h in ipairs(g.principales or {}) do if corto(h) ~= "" and s:find(corto(h), 1, true) then n = n + 3 end end
		if n >= 4 then misma[#misma + 1] = { s, n } end
		for h in pairs(deLaClase) do if h ~= "" and t:find("-" .. h .. "-", 1, true) then mia = true end end
		if mia then
			n = s:find("leveling", 1, true) and 150 or 0
			for k, v in pairs(gemas) do if t:find(k, 1, true) then n = math.max(n, v + (s:find("leveling", 1, true) and 150 or 0)) end end
			otras[#otras + 1] = { s, n }
		end
	end
	local function mejores(l)
		table.sort(l, function(a, b) if a[2] ~= b[2] then return a[2] > b[2] end return a[1] > b[1] end)
		local r = {}
		for i = 1, math.min(4, #l) do r[i] = l[i][1] end
		return r
	end
	return { misma = mejores(misma), clase = mejores(otras) }
end
-- Si con otra guia se puede subir de nivel para llegar a esta build. -> { misma = hace dano con lo mismo, nota = cuanto se parece (0: no sirve), arma = la que usa }
function O.comparar(p)
	local g, h = p.guia, p.otra
	if g.clase ~= h.clase then return { nota = 0 } end
	local a, suyas, comunes, campana, pasos = O.info_guia({ guia = g }), {}, 0, {}, 0
	for _, n in ipairs(O.info_guia({ guia = h }).dano) do suyas[n] = true end
	for _, n in ipairs(a.dano) do if suyas[n] then comunes = comunes + 1 end end
	if comunes > 0 and g.ascendencia == h.ascendencia then return { misma = true, nota = comunes } end
	for _, e in ipairs(h.etapas) do if (e.desde or 1) < 60 then campana[#campana + 1] = e pasos = math.max(pasos, #(e.habilidades or {})) end end
	if not campana[1] then return { nota = 0 } end
	local b = O.info_guia({ guia = { etapas = campana, ascendencia = h.ascendencia, clase = h.clase } })
	local n = parecido(a.estilo, b.estilo)
	return { nota = n < 300 and 0 or n + (g.ascendencia == h.ascendencia and 50 or 0) + 10 * math.min(8, pasos), arma = b.arma }
end
-- Los puntos de una build en un orden que se puede seguir: desde lo que ya esta dentro (el inicio de la clase), siempre al destacado mas cercano.
local function enCamino(meta, dentro, arbol, otro)
	local orden = {}
	local function vecinos(id) local n = arbol[id] or otro and otro[id] return n and n.linkedId or {} end
	while true do
		local cola, previo, visto, meta1 = {}, {}, {}, nil
		for id in pairs(dentro) do cola[#cola + 1] = id visto[id] = true end
		table.sort(cola)
		local i, ultimo = 1, nil
		while cola[i] and not meta1 do
			for _, o in ipairs(vecinos(cola[i])) do
				if meta[o] and not visto[o] then
					visto[o] = true previo[o] = cola[i] cola[#cola + 1] = o ultimo = o
					local n = arbol[o]
					if esNotable(n) or n.type == "Socket" then meta1 = o break end
				end
			end
			i = i + 1
		end
		meta1 = meta1 or ultimo
		if not meta1 then break end
		local tramo = {}
		while meta1 and not dentro[meta1] do table.insert(tramo, 1, meta1) meta1 = previo[meta1] end
		for _, id in ipairs(tramo) do dentro[id] = true orden[#orden + 1] = id end
	end
	local sueltos = {}
	for id in pairs(meta) do if not dentro[id] then sueltos[#sueltos + 1] = id end end
	table.sort(sueltos)
	for _, id in ipairs(sueltos) do orden[#orden + 1] = id end
	return orden
end
-- Codigo de Path of Building -> etapas con los puntos en un orden que se puede seguir.
function O.leer_pob(p)
	local ok, err = pcall(nuevaBuild, "Guia", p.xml)
	if not ok then return { error = "Path of Building no pudo abrir esa build." } end
	local nuevo = launch.main:LoadTree(latestTreeVersion)
	local r = { etapas = {}, objetos = {}, perdidos = 0 }
	for _, spec in ipairs(build.treeTab.specList) do
		local meta, queda = {}, 0
		for id, n in pairs(spec.allocNodes) do
			-- los que son solo de un set de armas se ponen con otros puntos: aqui van los normales
			if type(id) == "number" and n.type ~= "ClassStart" and n.type ~= "AscendClassStart" and (n.allocMode or 0) == 0 then
				if nuevo.nodes[id] then meta[id] = true queda = queda + 1 else r.perdidos = r.perdidos + 1 end
			end
		end
		if queda >= 10 then
			local dentro = {}
			for _, n in pairs(spec.nodes) do if n.type == "ClassStart" and n.alloc or n.type == "AscendClassStart" and n.alloc then dentro[n.id] = true end end
			local orden = enCamino(meta, dentro, nuevo.nodes, spec.nodes)
			local at = {}
			for id, o in pairs(spec.hashOverrides) do if meta[id] and NOMBRE_AT[o.dn] then at[tostring(id)] = NOMBRE_AT[o.dn] - 1 end end
			r.etapas[#r.etapas + 1] = { nombre = limpio(spec.title or "Build"), pasivos = orden, atributos = at }
			r.ascendencia, r.clase = spec.curAscendClassName, spec.curClassName
		end
	end
	if #r.etapas == 0 then return { error = "Esa build no tiene puntos puestos en el árbol." } end
	if r.ascendencia == "None" or not r.ascendencia then r.ascendencia = r.clase end
	local sk = build.skillsTab
	for i, e in ipairs(r.etapas) do
		local elegido
		for _, id in ipairs(sk.skillSetOrderList) do if limpio(sk.skillSets[id].title or "") == e.nombre then elegido = sk.skillSets[id] end end
		elegido = elegido or sk.skillSets[sk.skillSetOrderList[math.min(i, #sk.skillSetOrderList)]]
		local grupos = {}
		for _, g in ipairs(elegido and elegido.socketGroupList or {}) do
			local act, sop = {}, {}
			for _, gem in ipairs(g.gemList) do
				local gd = gem.gemData
				if gd and gd.gameId and g.enabled then
					if gd.grantedEffect and gd.grantedEffect.support then sop[#sop + 1] = gd.gameId else act[#act + 1] = gd.gameId end
				end
			end
			if act[1] and not g.source then
				for _, x in ipairs(sop) do act[#act + 1] = x end
				grupos[#grupos + 1] = act
			end
		end
		e.gemas = { { nombre = e.nombre, grupos = grupos } }
	end
	local it = build.itemsTab
	local ya = {}
	for _, id in ipairs(it.itemSetOrderList) do
		for hueco, s in pairs(it.itemSets[id]) do
			local o = type(s) == "table" and s.selItemId and it.items[s.selItemId]
			if o and o.baseName and not ya[hueco .. s.selItemId] then
				ya[hueco .. s.selItemId] = true
				local runas = {}
				for _, x in ipairs(o.runes or {}) do if x ~= "None" then runas[#runas + 1] = x end end
				local h = tostring(hueco):gsub("^Weapon 2", "Offhand"):gsub("^Weapon 1", "Weapon")
				r.objetos[#r.objetos + 1] = { hueco = h, base = o.baseName, unico = (o.rarity == "UNIQUE" or o.rarity == "RELIC") and o.title or nil, runas = runas }
			end
		end
	end
	for id, o in pairs(it.items) do if o.base and o.base.type == "Jewel" then r.objetos[#r.objetos + 1] = { hueco = "Jewel", base = o.baseName, unico = o.rarity == "UNIQUE" and o.title or nil, runas = {} } end end
	table.sort(r.objetos, function(a, b) return a.hueco .. a.base .. (a.unico or "") < b.hueco .. b.base .. (b.unico or "") end) -- la misma guia, siempre igual
	return r
end
-- Un archivo .build, el del planificador del juego, que tambien se baja de paginas como Mobalytics -> lo mismo que leer_pob.
-- Como es: https://www.pathofexile.com/developer/docs/game#buildplanner
function O.leer_build(p)
	local d, tree = p.build, launch.main:LoadTree(latestTreeVersion)
	local r, porTexto = { etapas = {}, objetos = {}, perdidos = 0 }, {}
	for id, n in pairs(tree.nodes) do if n.stringId then porTexto[n.stringId] = id end end
	local cortes, termina = { [1] = true }, false
	local function leer(x) -- desde y hasta que nivel sirve; sin niveles, siempre
		if type(x) ~= "table" then x = { id = x } end
		local l = x.level_interval
		if type(l) ~= "table" then l = { l } end
		local y = { id = x.id, desde = math.max(1, tonumber(l[1]) or 1), hasta = tonumber(l[2]) or 100, texto = x.additional_text, armas = x.weapon_set, sop = {} }
		cortes[y.desde] = true
		if y.hasta < 100 then termina = true cortes[y.hasta + 1] = true end
		for i, s in ipairs(x.support_skills or {}) do y.sop[i] = leer(s) end
		return y
	end
	local puntos, at, habilidades = {}, {}, {}
	for _, x in ipairs(d.passives or {}) do
		x = leer(x)
		local n = tree.nodes[porTexto[x.id or ""] or ""]
		if not n then r.perdidos = r.perdidos + 1
		elseif (x.armas or 0) == 0 and n.type ~= "ClassStart" and n.type ~= "AscendClassStart" then -- los de un set de armas se ponen con otros puntos
			x.id = n.id
			puntos[#puntos + 1] = x
			local antes
			for nombre, k in pairs(n.isAttribute and x.texto and NOMBRE_AT or {}) do -- el atributo que aconseja, si lo dice
				local i = x.texto:lower():find(nombre:lower(), 1, true)
				if i and i < (antes or 1e9) then antes = i at[tostring(n.id)] = k - 1 end
			end
		end
	end
	if not puntos[1] then return { error = "Esa build no tiene puntos puestos en el árbol." } end
	for _, x in ipairs(d.skills or {}) do
		x = leer(x)
		if nombreGema(x.id or "") then habilidades[#habilidades + 1] = x end
	end
	local asc, mios = tree.internalAscendNameMap[d.ascendancy or ""], {}
	for _, x in ipairs(puntos) do
		mios[x.id] = true
		asc = asc or tree.ascendNameMap[tree.nodes[x.id].ascendancyName or ""] -- si no dice la ascendencia, la de sus puntos
	end
	local clase = asc and asc.class
	for i = 0, 40 do -- sin ascendencia, la clase que empieza junto a ellos
		local c = not clase and tree.classes[i]
		for _, o in ipairs(c and (tree.nodes[c.startNodeId] or {}).linkedId or {}) do if mios[o] then clase = c end end
	end
	if not clase then return { error = "Esa build no tiene puntos puestos en el árbol." } end
	r.clase, r.ascendencia = clase.name, asc and asc.ascendClass.name or clase.name
	local niveles, ultima = {}, nil
	for c in pairs(cortes) do if c == 1 or termina and c <= 100 then niveles[#niveles + 1] = c end end
	table.sort(niveles)
	for _, c in ipairs(niveles) do
		-- si nada termina, los niveles solo dicen desde cuando se puede usar cada cosa: es la build final, en una sola etapa
		local function vale(x) return not termina or x.desde <= c and c <= x.hasta end
		local meta, lista, orden, grupos = {}, {}, {}, {}
		for i, x in ipairs(puntos) do if vale(x) and not meta[x.id] then meta[x.id] = true lista[#lista + 1] = { x.id, x.desde, i } end end
		table.sort(lista, function(a, b) if a[2] ~= b[2] then return a[2] < b[2] end return a[3] < b[3] end)
		local function inicio() return { [clase.startNodeId] = true, [asc and asc.ascendClass.startNodeId or clase.startNodeId] = true } end
		local dentro, saltos = inicio(), 0
		for i, x in ipairs(lista) do
			local toca = false
			for _, o in ipairs(tree.nodes[x[1]].linkedId or {}) do if dentro[o] then toca = true end end
			if not toca then saltos = saltos + 1 end
			dentro[x[1]] = true
			orden[i] = x[1]
		end
		if saltos > #orden / 20 then orden = enCamino(meta, inicio(), tree.nodes) end -- no venian en el orden de ponerlos
		for _, h in ipairs(habilidades) do
			if vale(h) then
				local g = { h.id }
				for _, y in ipairs(h.sop) do if vale(y) and nombreGema(y.id or "") then g[#g + 1] = y.id end end
				grupos[#grupos + 1] = g
			end
		end
		local firma = table.concat(orden, ",")
		for _, g in ipairs(grupos) do firma = firma .. "|" .. table.concat(g, ",") end
		if firma ~= ultima then
			local nombre = termina and "Level " .. c or "Build"
			r.etapas[#r.etapas + 1] = { nombre = nombre, pasivos = orden, atributos = at, gemas = { { nombre = nombre, grupos = grupos } } }
			ultima = firma
		end
	end
	local baseDe = {} -- de que base es cada unico
	for _, l in pairs(data.uniques) do
		for _, t in pairs(l) do
			local n, b = tostring(t):match("^%s*([^\n]+)\n([^\n]+)")
			if n and (not baseDe[n] or b < baseDe[n]) then baseDe[n] = b end
		end
	end
	for _, s in ipairs(d.inventory_slots or {}) do
		local unico = s.unique_name and s.unique_name:gsub("%s*%b()$", "") or nil
		local base = unico and baseDe[unico] or (s.additional_text or ""):gsub("<[^>]+>{([^}]*)}", "%1"):match("^%s*([^\n]-)%s*\n") or s.additional_text
		if base and data.itemBasesByName[base] then r.objetos[#r.objetos + 1] = { hueco = (tostring(s.inventory_id):gsub("%d+$", "")), base = base, unico = unico, runas = {} } end
	end
	return r
end
function O.acto() enemigo() recalcular() return foto() end
-- Pasivas que el registro del juego dice que acabas de poner o quitar (por su identificador interno).
function O.asignar(p)
	local spec = build.spec
	local tree, cambio = spec.tree, false
	if not tree.porTexto then
		tree.porTexto = {}
		for id, n in pairs(tree.nodes) do if n.stringId then tree.porTexto[n.stringId] = id end end
	end
	for _, x in ipairs(p.lista) do
		local n = spec.nodes[tree.porTexto[x[1]] or -1]
		if n and (n.alloc or false) ~= x[2] then
			n.alloc = x[2]
			n.allocMode = 0
			spec.allocNodes[n.id] = x[2] and n or nil
			cambio = true
		end
	end
	if cambio then IGUAL = nil spec:BuildAllDependsAndPaths() recalcular() end
	return foto()
end
function O.nodo(p)
	local n = build.spec.nodes[p.id]
	if not n then return { error = "no existe" } end
	local r = { id = n.id, nombre = n.dn, stats = n.sd, tipo = n.type, asignado = n.alloc or false, ids = {}, atributo = n.isAttribute }
	if not n.alloc then
		local c = camino(n)
		r.puntos, r.ids = #c, idsDe(c)
		if #c > 0 and #c < 60 then
			r.dps, r.ehp = ganancia(c)
			r.dpsSolo, r.ehpSolo = ganancia({ n })
		end
	else
		local calc, base = build.calcsTab:GetMiscCalculator()
		local o = calc({ removeNodes = { [n] = true } }, false, nil, false)
		r.dps, r.ehp = -pct(dpsDe(o), dpsDe(base)), -pct(o.TotalEHP, base.TotalEHP)
	end
	return r
end
-- Compara un objeto (texto en ingles) con lo que llevas puesto.
local HUECOS = { Ring = { "Ring 1", "Ring 2" }, Charm = { "Charm 1", "Charm 2", "Charm 3" } }
local COMPARA = { "CombinedDPS", "TotalEHP", "Life", "Mana", "Spirit", "Evasion", "FireResist", "ColdResist", "LightningResist", "ChaosResist",
	"EffectiveMovementSpeedMod", "Str", "Dex", "Int", "ReqStr", "ReqDex", "ReqInt", "SpiritUnreserved" }
function O.objeto(p)
	local ok, it = pcall(function() local i = new("Item"):Item(p.crudo) if i.base then i:BuildModList() end return i end)
	if not ok or not it.base then return { error = "base desconocida" } end
	local noCalcula = {}
	for _, l in ipairs({ it.runeModLines or {}, it.implicitModLines or {}, it.explicitModLines or {} }) do
		for _, m in ipairs(l) do if m.extra or not m.modList or #m.modList == 0 then noCalcula[#noCalcula + 1] = m.line end end
	end
	local calc, base = build.calcsTab:GetMiscCalculator()
	local r = { tipo = it.type, requiere = it.requirements and it.requirements.level or 0, nivel = build.characterLevel, noCalcula = noCalcula, opciones = {}, arma = it.base.type }
	local huecos = HUECOS[it.base.type]
	if not huecos and it.base.tags and it.base.tags.onehand and it.base.tags.weapon then
		-- llevas dos armas: se prueba en cada mano, para decirte cual reemplazar
		local s2 = build.itemsTab.slots["Weapon 2"]
		local w2 = s2 and build.itemsTab.items[s2.selItemId]
		if w2 and w2.base and w2.base.tags and w2.base.tags.weapon then huecos = { "Weapon 1", "Weapon 2" } end
	end
	for _, h in ipairs(huecos or { it:GetPrimarySlot() }) do
		local s = build.itemsTab.slots[h]
		local act = s and build.itemsTab.items[s.selItemId]
		local o = calc({ repSlotName = h, repItem = it }, false, nil, false)
		local op = { hueco = h, dps = pct(dpsDe(o), dpsDe(base)), ehp = pct(o.TotalEHP, base.TotalEHP), antes = {}, despues = {} }
		for _, c in ipairs(COMPARA) do op.antes[c], op.despues[c] = num(base[c]), num(o[c]) end
		if act then
			op.actual, op.rareza = act.title or act.name, act.rarity
			local function firma(x) local t = { x.baseName } for _, l in ipairs({ x.implicitModLines or {}, x.explicitModLines or {} }) do for _, m in ipairs(l) do t[#t + 1] = limpio(m.line):lower() end end table.sort(t) return table.concat(t, "|") end
			op.mismo = firma(act) == firma(it)
		end
		r.opciones[#r.opciones + 1] = op
	end
	return r
end

-- Te pusiste algo y tu cuenta aun no lo muestra: se pone aqui, hasta la proxima lectura.
function O.equipar(p)
	local ok, it = pcall(function() local i = new("Item"):Item(p.crudo) if i.base then i:BuildModList() end return i end)
	local s = build.itemsTab.slots[p.hueco or ""]
	if not ok or not it.base or not s then return { error = "no se pudo poner" } end
	build.itemsTab:AddItem(it, true)
	s:SetSelItemId(it.id)
	build.itemsTab:PopulateSlots()
	recalcular()
	return foto()
end

-- Una esencia, probada en cada pieza que llevas: que le agregaria y cuanto cambiaria tu dano y tu aguante.
-- La regla de uso (magica a rara, o cambiar un modificador al azar de una rara) la dice el texto de la esencia, no el motor.
function O.esencia(p)
	local es
	for _, e in pairs(data.essences) do if e.name == p.nombre then es = e break end end
	if not es then return { error = "no conozco esa esencia" } end
	local function patron(l) return (limpio(l):gsub("%([%d%.]+%-[%d%.]+%)", "#"):gsub("%+?%-?%d[%d%.]*", "#"):gsub("%+#", "#"):lower()) end
	local calc, base = build.calcsTab:GetMiscCalculator()
	local r = { sirve = {}, piezas = {}, nivel = build.characterLevel }
	for tipo in pairs(es.mods) do r.sirve[#r.sirve + 1] = tipo end
	table.sort(r.sirve)
	for _, h in ipairs({ "Weapon 1", "Weapon 2", "Helmet", "Body Armour", "Gloves", "Boots", "Belt", "Amulet", "Ring 1", "Ring 2" }) do
		local s = build.itemsTab.slots[h]
		local act = s and build.itemsTab.items[s.selItemId]
		local id = act and act.base and es.mods[act.type == "Staff" and act.base.subType or act.type]
		local m = id and (act.affixes and act.affixes[id] or data.itemMods.Exclusive[id] or data.itemMods.Item[id])
		if m then
			local x = { hueco = h, nombre = act.title or act.name, rareza = act.rarity, base = act.baseName, pide = act.requirements and act.requirements.level or 0, atributos = #act.explicitModLines, agrega = {}, dps = 0, ehp = 0 }
			x.quedaria = math.max(x.pide, math.floor((m.level or 0) * 0.8)) -- un modificador pide el 80% de su nivel: la pieza puede quedar fuera de tu alcance
			local tiene = {}
			for _, l in ipairs(act.explicitModLines) do tiene[patron(l.line)] = true end
			for i, l in ipairs(m) do x.agrega[i] = limpio(l) if tiene[patron(l)] then x.repetido = true end end
			local ok, o = pcall(function()
				local it = new("Item"):Item(act:BuildRaw())
				for _, l in ipairs(m) do it.explicitModLines[#it.explicitModLines + 1] = { line = l, modTags = m.modTags, crafted = true } end
				it:BuildAndParseRaw()
				return calc({ repSlotName = h, repItem = it }, false, nil, false)
			end)
			if ok and o then x.dps, x.ehp, x.vida, x.mana = pct(dpsDe(o), dpsDe(base)), pct(o.TotalEHP, base.TotalEHP), num(o.Life) - num(base.Life), num(o.Mana) - num(base.Mana) else x.fallo = true end
			r.piezas[#r.piezas + 1] = x
		end
	end
	return r
end

-- Un frasco de vida o mana frente al que llevas: cuanto recupera, en cuanto tiempo y cuantas veces se puede usar.
function O.frasco(p)
	local ok, it = pcall(function() local i = new("Item"):Item(p.crudo) if i.base then i:BuildModList() end return i end)
	if not ok or not it.base or not it.base.flask or not (it.base.flask.life or it.base.flask.mana) then return { error = "no es un frasco de vida o mana" } end
	local vida = it.base.flask.life and true or false
	local function datos(x)
		local f = x.flaskData or {}
		return { nombre = x.title or x.name, base = x.baseName, rareza = x.rarity, total = num(vida and f.lifeTotal or f.manaTotal),
			instantaneo = num(f.instantPerc), duracion = num(f.duration), usa = num(f.chargesUsed), cargas = num(f.chargesMax),
			nivel = x.requirements and x.requirements.level or 0 }
	end
	local s = build.itemsTab.slots[vida and "Flask 1" or "Flask 2"]
	local act = s and build.itemsTab.items[s.selItemId]
	local o = build.calcsTab.mainOutput
	return { vida = vida, nuevo = datos(it), actual = act and act.base and act.base.flask and datos(act) or nil, maximo = num(vida and o.Life or o.Mana), nivel = build.characterLevel }
end

-- Geometria del arbol (arbol principal + Deadeye)
function O.arbol()
	local tree = build.spec.tree
	local nodos, lineas = {}, {}
	local function vale(n) return n and n.x and (not n.ascendancyName or n.ascendancyName == (guia.ascendencia or "Deadeye")) and n.type ~= "OnlyImage" end
	for id, n in pairs(tree.nodes) do
		if vale(n) and type(id) == "number" then
			local color = (n.isAttribute and "a") or "n"
			if not n.isAttribute then
				local i = (n.icon or ""):lower()
				color = (i:find("cold") or i:find("freez") or i:find("chill") or i:find("ice")) and "f" or (i:find("evasion") or i:find("deflect")) and "e"
					or (i:find("bow") or i:find("projectile") or i:find("arrow") or i:find("accuracy")) and "b" or (i:find("crit")) and "c" or (i:find("life") or i:find("regen")) and "v" or "n"
			end
			local s = build.spec.nodes[id]  -- con el nombre que ve tu clase
			nodos[#nodos + 1] = { id, math.floor(n.x), math.floor(n.y), n.type, (s and s.dn) or n.dn or n.name, color, n.ascendancyName and 1 or 0, n.stringId or "" }
			for _, c in ipairs(n.connections or {}) do
				local o = tree.nodes[c.id]
				if vale(o) and o ~= n and n.ascendancyName == o.ascendancyName and n.type ~= "ClassStart" and o.type ~= "ClassStart" then
					local l = { id, c.id }
					local orb = c.orbit or 0
					local r = orb ~= 0 and tree.orbitRadii[math.abs(orb) + 1]
					local cx, cy, rad
					if r then
						rad = r * tree.scaleImage
						local dx, dy = o.x - n.x, o.y - n.y
						local d = math.sqrt(dx * dx + dy * dy)
						if d > 0 and d < rad * 2 then
							local perp = math.sqrt(rad * rad - d * d / 4) * (orb > 0 and 1 or -1)
							cx, cy = n.x + dx / 2 + perp * dy / d, n.y + dy / 2 - perp * dx / d
						end
					elseif n.g == o.g and n.o == o.o and n.o and n.o > 0 and n.group then
						cx, cy = n.group.x * tree.scaleImage, n.group.y * tree.scaleImage
						rad = math.sqrt((n.x - cx) ^ 2 + (n.y - cy) ^ 2)
					end
					if cx then l[3], l[4], l[5] = math.floor(cx), math.floor(cy), math.floor(rad) end
					lineas[#lineas + 1] = l
				end
			end
		end
	end
	-- inicio de la clase: el juego dibuja la ascendencia junto a el (Path of Building, en otra parte del mapa)
	local c = build.spec.curClass and tree.nodes[build.spec.curClass.startNodeId]
	return { nodos = nodos, lineas = lineas, inicio = c and { math.floor(c.x), math.floor(c.y) } }
end

for _, t in pairs(launch.main.tree) do t.connectors = {} end -- las lineas del arbol, que solo sirven para dibujarlo
limpiar(0)
local NO_TOCA = { importar = true, asignar = true, objeto = true, frasco = true, esencia = true, gemas = true, catalogo = true } -- las demas pueden cambiar a tu personaje
salida:write("@@LISTO\n") salida:flush()
for linea in io.stdin:lines() do
	local p = json.decode(linea)
	local r
	if not p or not O[p.orden] then r = { error = "orden desconocida" }
	else
		acto = tonumber(p.acto) or acto
		PANEL = p.panel
		if not NO_TOCA[p.orden] then IGUAL = nil end
		local ok, v = xpcall(function() return O[p.orden](p) end, debug.traceback)
		if ok then r = v else log(v) r = { error = "Fallo interno del motor: " .. tostring(v):match("[^\n]+") } end
	end
	salida:write("@@" .. json.encode(r) .. "\n")
	salida:flush()
	r = nil
	limpiar(6)
end
