// Crea datos/bases.json: id interno -> [nombre, clase del filtro, nivel, defensa] con los datos abiertos de RePoE. Repetir tras un parche.
const fs=require('fs'),path=require('path');
const C={Bow:'Bows',Quiver:'Quivers',Crossbow:'Crossbows',Spear:'Spears',Warstaff:'Quarterstaves',Staff:'Staves',Wand:'Wands',Sceptre:'Sceptres',Focus:'Foci',Buckler:'Bucklers',Targe:'Targes',CrestShield:'Crest Shields',TowerShield:'Tower Shields',
'One Hand Mace':'One Hand Maces','Two Hand Mace':'Two Hand Maces','One Hand Sword':'One Hand Swords','Two Hand Sword':'Two Hand Swords',Dagger:'Daggers',Talisman:'Talismans',TrapTool:'Traps','Body Armour':'Body Armours',Helmet:'Helmets',Gloves:'Gloves',Boots:'Boots',
Ring:'Rings',Amulet:'Amulets',Belt:'Belts',Jewel:'Jewels',LifeFlask:'Life Flasks',ManaFlask:'Mana Flasks',UtilityFlask:'Charms',SoulCore:'Augment'};
(async()=>{const a=await(await fetch('https://repoe-fork.github.io/poe2/base_items.min.json')).json(),o={};
for(const [k,v] of Object.entries(a)){if(!C[v.item_class]||!v.name||v.release_state==='unreleased'||/DNT|UNUSED/.test(v.name))continue;const t=v.tags||[];const d=t.find(x=>/^(str|dex|int|str_dex|str_int|dex_int|str_dex_int)_armour$/.test(x));o[k]=[v.name,C[v.item_class],v.drop_level||1,d?d.replace('_armour',''):'']}
const u={};for(const x of Object.values(await(await fetch('https://repoe-fork.github.io/poe2/uniques.min.json')).json()))u[x.visual_identity.id.replace(/_+$/,'')]=x.name;
fs.writeFileSync(path.join(__dirname,'../datos/bases.json'),JSON.stringify({bases:o,unicos:u}));const c={};for(const v of Object.values(o))c[v[1]]=(c[v[1]]||0)+1;console.log(Object.keys(o).length,c,[...new Set(Object.values(o).map(v=>v[3]))])})();
