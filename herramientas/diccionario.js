// Arma datos/objetos-es.json (espanol -> ingles) con los datos abiertos (licencia MIT) de
// https://github.com/Kvan7/Exiled-Exchange-2 . Volver a ejecutarlo cuando salga un parche: node herramientas/diccionario.js
const fs=require('fs'),path=require('path'),B='https://raw.githubusercontent.com/Kvan7/Exiled-Exchange-2/master/renderer/public/data/es/';
(async()=>{const leer=async f=>(await(await fetch(B+f)).text()).split('\n').filter(Boolean).map(l=>JSON.parse(l));
const bases={},unicos={},gemas={},otros={},stats=[];
for(const i of await leer('items.ndjson')){if(i.namespace==='ITEM'&&!i.craftable)otros[i.name]=i.refName;else if(i.namespace==='ITEM')bases[i.name]=[i.refName,i.craftable.category];else if(i.namespace==='UNIQUE')unicos[i.name]=i.refName;else if(i.namespace==='GEM')gemas[i.name]=i.refName}
// algunos atributos vienen agrupados en "stats" (mismo texto, distintos usos)
const raros=new Set();for(const g of await leer('stats.ndjson'))for(const s of g.stats||[g]){if(s.fromAreaMods||/ in (Map|this Area|your Maps)$/.test(s.ref))continue;const ref=s.ref.replace(/\+#/g,'#').replace(/\s*\((Local|Global)\)/i,'');if(/\([^)]*\)/.test(ref))raros.add(ref);for(const m of s.matchers||[])stats.push([m.string.replace(/\+#/g,'#'),ref,m.negate?1:0,m.value??null])}
console.log('con parentesis:',[...raros].slice(0,12));
fs.writeFileSync(path.join(__dirname,'../datos/objetos-es.json'),JSON.stringify({bases,unicos,gemas,otros,stats}));console.log(Object.keys(bases).length,'bases',Object.keys(unicos).length,'unicos',Object.keys(gemas).length,'gemas',stats.length,'atributos',[...new Set(Object.values(bases).map(b=>b[1]))].join(', '))})();
