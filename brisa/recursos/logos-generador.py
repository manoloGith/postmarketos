import re
import math
C=120
def P(r,a): a=math.radians(a-90); return (C+r*math.cos(a), C+r*math.sin(a))
def f(p): return f"{p[0]:.2f} {p[1]:.2f}"
def sector(r0,r1,a0,a1):
    p0=P(r1,a0);p1=P(r1,a1)
    if r0<=0:
        return f"M{C} {C} L{f(p0)} A{r1} {r1} 0 0 1 {f(p1)} Z"
    q0=P(r0,a1);q1=P(r0,a0)
    return f"M{f(p0)} A{r1} {r1} 0 0 1 {f(p1)} L{f(q0)} A{r0} {r0} 0 0 0 {f(q1)} Z"
RELIEVE='<linearGradient id="rl" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".38"/><stop offset=".45" stop-color="#fff" stop-opacity="0"/><stop offset=".7" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".35"/></linearGradient><mask id="mk"><g fill="#fff" stroke="#fff">MASCARA</g></mask>'
def svg(body,defs="",mascara=None):
    extra=""
    if mascara:
        defs+=RELIEVE.replace("MASCARA",mascara)
        extra='<rect width="240" height="240" fill="url(#rl)" mask="url(#mk)"/>'
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 240"><defs>{defs}</defs>{body}{extra}</svg>'

sombra='<filter id="s" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="6" stdDeviation="7" flood-color="#000" flood-opacity="0.55"/></filter>'
sombra_s='<filter id="t" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="2" stdDeviation="2.5" flood-color="#000" flood-opacity="0.45"/></filter>'
pal=["#ff8a5c","#ff5c8a","#b05cff","#5c7cff","#1fb6c9","#3cd68a"]

# 1 Pétalos
defs=sombra
body='<g filter="url(#s)">'
for i,c in enumerate(pal):
    a0=i*60+3; a1=(i+1)*60-3; m=math.radians(i*60+30-90)
    dx,dy=4*math.cos(m),4*math.sin(m)
    defs+=f'<radialGradient id="g{i}" cx="120" cy="120" r="104" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="{c}"/><stop offset="0.55" stop-color="{c}"/><stop offset="1" stop-color="{c}" stop-opacity=".78"/></radialGradient>'
    body+=f'<path d="{sector(0,100,a0,a1)}" transform="translate({dx:.2f} {dy:.2f})" fill="url(#g{i})" stroke="#fff" stroke-opacity=".9" stroke-width="3" stroke-linejoin="round"/>'
body+='</g>'
open('1_petalos.svg','w').write(svg(body,defs,re.sub(r'filter="url\(#.\)"','',body)))

# 2 Turbina (brisa): aspas curvas
defs=sombra+'<linearGradient id="t0" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#7ee8fa"/><stop offset="1" stop-color="#1f6fe0"/></linearGradient><linearGradient id="t1" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#b8f3ff"/><stop offset="1" stop-color="#3a8fe8"/></linearGradient>'
body='<g filter="url(#s)"><circle cx="120" cy="120" r="102" fill="#0c2340" stroke="#fff" stroke-opacity=".25" stroke-width="2"/>'
for i in range(6):
    a0=i*60; a1=a0+60
    p0=P(98,a0);p1=P(98,a1); cp=P(70,a0+70); cq=P(55,a1+40)
    d=f"M{C} {C} Q{f(P(60,a0-25))} {f(p0)} A98 98 0 0 1 {f(p1)} Q{f(P(55,a1-20))} {C} {C} Z"
    body+=f'<path d="{d}" fill="url(#t{i%2})" stroke="#0c2340" stroke-width="3" stroke-linejoin="round"/>'
body+='<circle cx="120" cy="120" r="14" fill="#fff" stroke="#0c2340" stroke-width="3"/></g>'
open('2_turbina.svg','w').write(svg(body,defs,'<circle cx="120" cy="120" r="102"/>'))

# 3 Anillo de cristal
defs=sombra+sombra_s+'<linearGradient id="brillo" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/></linearGradient>'
body='<g filter="url(#s)">'
for i,c in enumerate(pal):
    defs+=f'<linearGradient id="a{i}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".35"/><stop offset=".35" stop-color="{c}"/><stop offset="1" stop-color="{c}"/></linearGradient>'
    body+=f'<path d="{sector(50,102,i*60+4,(i+1)*60-4)}" fill="url(#a{i})" stroke="#fff" stroke-opacity=".55" stroke-width="2" stroke-linejoin="round"/>'
body+='<ellipse cx="120" cy="72" rx="78" ry="44" fill="url(#brillo)" opacity=".8"/>'
body+='</g><circle cx="120" cy="120" r="22" fill="#fff" filter="url(#t)"/>'
open('3_anillo.svg','w').write(svg(body,defs,''.join(f'<path d="{sector(50,102,i*60+4,(i+1)*60-4)}"/>' for i in range(6))))

# 4 Gema facetada
defs=sombra+'<linearGradient id="bisel" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#e8e4ff"/><stop offset="1" stop-color="#3b2d8f"/></linearGradient>'
luces=["#9d8cff","#7a66f0","#5a46d6","#4330b8","#6a55e6","#b6a8ff"]
body='<g filter="url(#s)"><circle cx="120" cy="120" r="106" fill="url(#bisel)"/>'
for i,c in enumerate(luces):
    body+=f'<path d="{sector(0,96,i*60,(i+1)*60)}" fill="{c}" stroke="#2a1f78" stroke-width="2.5" stroke-linejoin="round"/>'
body+='<circle cx="120" cy="120" r="96" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width="2"/><circle cx="120" cy="120" r="20" fill="#ece8ff" stroke="#2a1f78" stroke-width="2.5"/></g>'
open('4_gema.svg','w').write(svg(body,defs,'<circle cx="120" cy="120" r="106"/>'))

# 5 Explosión suave (pastel, esquinas redondeadas)
defs=sombra_s
past=["#ffd4a8","#ffb3c7","#d9c2ff","#b8ccff","#a8ecf0","#bff0c8"]
body=''
for i,c in enumerate(past):
    m=math.radians(i*60+30-90); dx,dy=11*math.cos(m),11*math.sin(m)
    body+=f'<path d="{sector(0,88,i*60+2,(i+1)*60-2)}" transform="translate({dx:.2f} {dy:.2f})" fill="{c}" stroke="{c}" stroke-width="10" stroke-linejoin="round" filter="url(#t)"/>'
    body+=f'<path d="{sector(0,88,i*60+2,(i+1)*60-2)}" transform="translate({dx:.2f} {dy:.2f})" fill="none" stroke="#fff" stroke-opacity=".7" stroke-width="2" stroke-linejoin="round"/>'
open('5_explosion.svg','w').write(svg(body,defs,re.sub(r'filter="url\(#.\)"','',body)))
print("ok")
