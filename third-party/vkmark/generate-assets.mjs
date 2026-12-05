// Original mathematical test assets for the vkmark Basalto variant, 2026-10-14.
// SPDX-License-Identifier: LGPL-2.1-or-later
// No upstream models, logos, textures or photographs are used.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { deflateSync } from 'node:zlib';
const root = resolve(process.argv[2] ?? '');
if (!process.argv[2]) throw Error('Pass the vkmark source data directory');
for (const d of ['models', 'textures']) mkdirSync(join(root, d), { recursive: true });
const crc = bytes => { let c = 0xffffffff; for (const b of bytes) { c ^= b; for (let k=0;k<8;k++) c=(c>>>1)^((c&1)?0xedb88320:0); } return (c^0xffffffff)>>>0; };
function chunk(type, bytes) { const t=Buffer.from(type), h=Buffer.alloc(4), c=Buffer.alloc(4); h.writeUInt32BE(bytes.length); c.writeUInt32BE(crc(Buffer.concat([t,bytes]))); return Buffer.concat([h,t,bytes,c]); }
function png(name,w,h,pixel) {
  const raw=Buffer.alloc(h*(w*4+1));
  for(let y=0;y<h;y++) for(let x=0;x<w;x++) raw.set(pixel(x,y,w,h).map(v=>Math.max(0,Math.min(255,Math.round(v)))), y*(w*4+1)+1+x*4);
  const hdr=Buffer.alloc(13); hdr.writeUInt32BE(w,0); hdr.writeUInt32BE(h,4); hdr[8]=8; hdr[9]=6;
  writeFileSync(join(root,'textures',name),Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',hdr),chunk('IDAT',deflateSync(raw)),chunk('IEND',Buffer.alloc(0))]));
}
const colors=[[216,141,87],[75,174,208],[129,184,114],[190,94,154],[219,193,88],[111,115,217]];
const background=(x,y,w,h)=> {
  const col=colors[Math.min(5,Math.floor(x/w*6))];
  const shade=.25+.75*(1-y/h);
  const grid=(x%40<1||y%40<1)?30:0;
  return [...col.map(c=>c*shade+grid),255];
};
png('desktop-background-800x600.png',800,600,background);
png('desktop-background-1920x1080.png',1920,1080,background);
png('desktop-window.png',256,256,(x,y)=> {
  const r=Math.hypot(x-128,y-128), band=Math.floor(r/8)%2;
  if(r>120)return [0,0,0,0];
  return y<128?[216,band?190:65,87,240]:[band?60:190,160,220,240];
});
png('basalto-detail.png',512,512,(x,y)=> {
  const size=x<256?8:32, v=(Math.floor(x/size)+Math.floor(y/size))%2;
  const c=colors[Math.floor(y/512*6)];
  return [...c.map(n=>v?n:Math.round(n*.3)),255];
});
let cube='# Original Basalto diagnostic cube; LGPL-2.1-or-later\n';
const faces=[[[1,0,0],[1,-1,-1],[1,1,-1],[1,1,1],[1,-1,1]],[[-1,0,0],[-1,-1,1],[-1,1,1],[-1,1,-1],[-1,-1,-1]],[[0,1,0],[-1,1,-1],[-1,1,1],[1,1,1],[1,1,-1]],[[0,-1,0],[-1,-1,1],[-1,-1,-1],[1,-1,-1],[1,-1,1]],[[0,0,1],[-1,-1,1],[1,-1,1],[1,1,1],[-1,1,1]],[[0,0,-1],[1,-1,-1],[-1,-1,-1],[-1,1,-1],[1,1,-1]]];
faces.forEach(([n,...vertices],i)=>{vertices.forEach((v,j)=>{cube+=`v ${v.join(' ')}\nvt ${[[0,0],[1,0],[1,1],[0,1]][j].join(' ')}\nvn ${n.join(' ')}\n`;});const v=j=>`${4*i+j}/${4*i+j}/${4*i+j}`;cube+=`f ${v(1)} ${v(2)} ${v(3)}\nf ${v(1)} ${v(3)} ${v(4)}\n`;});
writeFileSync(join(root,'models','basalto-cube.obj'),cube);
const norm=a=>{const l=Math.hypot(...a);return a.map(v=>v/l);};
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const point=t=>[(2+.7*Math.cos(3*t))*Math.cos(2*t),(2+.7*Math.cos(3*t))*Math.sin(2*t),.7*Math.sin(3*t)];
let knot='# Original Basalto mathematical trefoil; LGPL-2.1-or-later\n';
const rings=160,sides=20;
for(let i=0;i<rings;i++) {const t=i*2*Math.PI/rings,p=point(t),q=point(t+.001),tangent=norm(q.map((v,k)=>v-p[k])),a=norm(cross(tangent,[0,0,1])),b=norm(cross(tangent,a));for(let j=0;j<sides;j++){const u=j*2*Math.PI/sides,n=a.map((v,k)=>v*Math.cos(u)+b[k]*Math.sin(u));knot+=`v ${p.map((v,k)=>(v+.3*n[k]).toFixed(7)).join(' ')}\nvn ${n.map(v=>v.toFixed(7)).join(' ')}\n`;}}
for(let i=0;i<rings;i++)for(let j=0;j<sides;j++){const a=i*sides+j+1,b=((i+1)%rings)*sides+j+1,c=((i+1)%rings)*sides+(j+1)%sides+1,d=i*sides+(j+1)%sides+1; knot+=`f ${a}//${a} ${b}//${b} ${c}//${c}\nf ${a}//${a} ${c}//${c} ${d}//${d}\n`;}
writeFileSync(join(root,'models','basalto-knot.obj'),knot);
