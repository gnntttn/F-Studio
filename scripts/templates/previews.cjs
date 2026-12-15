// SPDX-License-Identifier: AGPL-3.0-or-later
// Run from the repo root with Playwright and Chromium. Illustrated transition
// samples, 16 cells each. No user media, network or third-party artwork.
const {chromium}=require("playwright"), fs=require("fs");
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.CHROMIUM || "/usr/bin/chromium"});
 try{
 const page=await browser.newPage();
 const recipes=JSON.parse(fs.readFileSync("src/crates/concat-host/src/templates/collection.json"));
 for(const [index,name] of [...new Set(recipes.map(r=>r.transition))].entries()){
 const url=await page.evaluate(({index,name})=>{
 const canvas=(n)=>{let c=document.createElement("canvas");c.width=c.height=n;return c};
 const sheet=canvas(640), output=sheet.getContext("2d");
 function scene(i){
 let r=canvas(360),g=r.getContext('2d');
 let h=(i*79+222)%360;
 let fill=(v,s,l)=>"hsl("+((h+v)%360)+" "+s+"% "+l+"%)";
 let sky=g.createLinearGradient(0,0,0,325);sky.addColorStop(0,fill(0,75,25));sky.addColorStop(.58,fill(64,85,70));sky.addColorStop(1,fill(150,90,78));g.fillStyle=sky;g.fillRect(0,0,360,360);
 g.fillStyle='#ffedb9';g.beginPath();g.arc(92+i*61%175,103+i*27%62,45+i%3*13,0,Math.PI*2);g.fill();
 for(let j=0;j<4;j++){
 g.fillStyle=fill(j*7,62,48-j*12);g.beginPath();g.moveTo(0,360);
 for(let x=0;x<=360;x+=3){let y=175+j*39+35*Math.cos(x/62+i*2+j)+15*Math.sin(x/28-j*2)+7*Math.cos(x/13+i);
 if(i%3==0)y=205+j*43-98*Math.abs(Math.sin(Math.floor(x/28)*3.81+i+j));
 if(i%3==1)y=190+j*45+35*Math.cos(x/72+i+j);
 g.lineTo(x,y)}
 g.lineTo(360,360);g.fill();}
 g.fillStyle='rgba(255,255,255,.7)';for(let j=0;j<34;j++){g.fillRect((j*91+i*23)%360,(j*39+i*5)%109,j%4?1:2,2)}
 return r;
 }
 const a=scene(index),b=scene(index+1);
 for(let n=0;n<16;n++){
 const c=canvas(160),g=c.getContext("2d"),p=Math.max(0,Math.min(1,(n-2)/11)),q=Math.sin(p*Math.PI);
 const draw=(img,z=1,x=0,y=0)=>g.drawImage(img,80-80*z+x,80-80*z+y,160*z,160*z);
 draw(a,1+n*.006);
 g.save();
 if(name.startsWith("fade-")){
 draw(p<.5?a:b);g.fillStyle=name.slice(5);g.globalAlpha=q;g.fillRect(0,0,160,160);
 }else if(name==="dot-reveal"||name==="diamond-wave"){
 g.beginPath();
 for(let x=0;x<=160;x+=16) for(let y=0;y<=160;y+=16){
 let r=Math.max(0,Math.min(17,(p*2-x/160)*17));g.moveTo(x+r,y);
 if(name==="dot-reveal")g.arc(x,y,r,0,7);else{g.lineTo(x,y+r);g.lineTo(x-r,y);g.lineTo(x,y-r);g.closePath()}
 }g.clip();draw(b);
 }else if(name==="clock-wipe"||name==="shape-wipe"){
 g.beginPath();g.moveTo(80,80);g.arc(80,80,name==="clock-wipe"?120:120*p,-Math.PI/2,Math.PI*(name==="clock-wipe"?2*p:2)-Math.PI/2);g.closePath();g.clip();draw(b);
 }else if(name==="page-curl"||name==="linear-wipe"||name==="luma-wipe"){
 g.beginPath();const k=name==="linear-wipe"?0:68*q;
 g.moveTo(160-160*p-k,160);g.lineTo(160-160*p+k,0);g.lineTo(160,0);g.lineTo(160,160);g.clip();draw(b);
 if(name==="page-curl"){g.lineWidth=q*16;g.strokeStyle="white";g.stroke()}
 }else if(name==="slide"){draw(b,1,(1-p)*160)}
 else{
 g.globalAlpha=p;
 if(name.includes("blur")||name.includes("streak"))g.filter="blur("+(7*q)+"px)";
 draw(b,1+q*(name.includes("zoom")?.55:.12),name==="horizontal-streak"?35*q:0,name==="vertical-streak"?35*q:0);
 if(name==="rgb-split-wipe"){g.globalCompositeOperation="screen";g.globalAlpha=q*.55;draw(b,1,16*q)}
 }
 g.restore();output.drawImage(c,n%4*160,Math.floor(n/4)*160);
 }
 return sheet.toDataURL("image/jpeg",.83);
 },{index,name});
 fs.writeFileSync("src/crates/concat/cards/preview-"+name+".jpg",Buffer.from(url.split(",")[1],"base64"));
 }
 }finally{await browser.close()}
})();
