import math, json
def oklch_to_hex(L, C, h):
    a, b = C*math.cos(math.radians(h)), C*math.sin(math.radians(h))
    l_ = L + 0.3963377774*a + 0.2158037573*b; m_ = L - 0.1055613458*a - 0.0638541728*b; s_ = L - 0.0894841775*a - 1.2914855480*b
    l, m, s = l_**3, m_**3, s_**3
    rgb = [ 4.0767416621*l - 3.3077115913*m + 0.2309699292*s,
           -1.2684380046*l + 2.6097574011*m - 0.3413193965*s,
           -0.0041960863*l - 0.7034186147*m + 1.7076147010*s]
    def gam(x):
        x = min(max(x, 0.0), 1.0)
        return 12.92*x if x <= 0.0031308 else 1.055*x**(1/2.4) - 0.055
    return '#' + ''.join(f'{round(gam(v)*255):02x}' for v in rgb)
def lum(hexc):
    r, g, b = (int(hexc[i:i+2], 16)/255 for i in (1, 3, 5))
    f = lambda c: c/12.92 if c <= 0.04045 else ((c+0.055)/1.055)**2.4
    return 0.2126*f(r) + 0.7152*f(g) + 0.0722*f(b)
def contrast(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True); return (la+0.05)/(lb+0.05)

steps = [50,100,200,300,400,500,600,700,800,900,950]
Ls    = [0.975,0.950,0.900,0.830,0.740,0.640,0.555,0.480,0.400,0.320,0.255]
def scale(hue, cmax, cmin=None):
    out = {}
    for s, L in zip(steps, Ls):
        # chroma peaks mid-scale, tapers at the ends so tints stay clean
        t = 1 - abs((L-0.56)/0.42); c = (cmin or 0) + (cmax-(cmin or 0))*max(0.15, min(1, t))
        out[s] = oklch_to_hex(L, c, hue)
    return out
P = {
 "neutral": scale(265, 0.018, 0.006),   # cool grey, faintly indigo-tinted
 "indigo":  scale(277, 0.200, 0.030),   # accent: indigo leaning violet
 "green":   scale(150, 0.150, 0.025),
 "amber":   scale(75,  0.150, 0.030),
 "red":     scale(25,  0.190, 0.030),
}
# a deeper neutral run for dark-theme surfaces
P["ink"] = {k: oklch_to_hex(L, 0.014, 265) for k, L in {"0":0.155,"1":0.185,"2":0.215,"3":0.250,"4":0.300}.items()}
json.dump(P, open(__file__.replace("palette.py","palette.json"),"w"), indent=1)
for name, sc in P.items(): print(f"{name:<8}", " ".join(f"{k}:{v}" for k, v in sc.items()))
