import json, importlib.util

P = json.load(open("palette.json")); N, I, G, A, R, K = P["neutral"], P["indigo"], P["green"], P["amber"], P["red"], P["ink"]
def lum(h):
    r,g,b=(int(h[i:i+2],16)/255 for i in (1,3,5)); f=lambda c:c/12.92 if c<=0.04045 else((c+0.055)/1.055)**2.4
    return .2126*f(r)+.7152*f(g)+.0722*f(b)
def cr(a,b): x,y=sorted((lum(a),lum(b)),reverse=True); return (x+.05)/(y+.05)
T = {
 "light": {
  "bg.app": "#ffffff", "bg.sidebar": N["50"], "bg.rail": N["100"], "bg.raised": "#ffffff", "bg.sunken": N["50"],
  "bg.hover": N["100"], "bg.selected": I["100"], "border.subtle": N["200"], "border.strong": N["300"], "border.control": N["500"],
  "text.primary": N["950"], "text.secondary": N["800"], "text.muted": N["700"], "text.disabled": N["400"],
  "accent.solid": I["600"], "accent.solid.hover": I["700"], "accent.subtle": I["50"], "accent.text": I["700"], "text.on-accent": "#ffffff",
  "focus.ring": I["500"], "mention.bg": I["100"], "mention.text": I["800"],
  "success": G["600"], "success.text": G["700"], "warning": A["500"], "warning.text": A["700"], "danger": R["600"], "danger.text": R["700"], "danger.solid": R["600"], "danger.solid.hover": R["700"], "text.on-danger": "#ffffff",
  "presence.online": G["600"], "presence.idle": A["500"], "presence.dnd": R["600"], "presence.offline": N["500"],
  "avatar.1": "#9f4d48", "avatar.2": "#915c08", "avatar.3": "#3b793f", "avatar.4": "#007b82", "avatar.5": "#3a6aa7", "avatar.6": "#7c5598", "text.on-avatar": "#ffffff",
  "shimmer": "#ffffff99",
 },
 "dark": {
  "bg.app": K["1"], "bg.sidebar": K["0"], "bg.rail": K["0"], "bg.raised": K["3"], "bg.sunken": K["0"],
  "bg.hover": K["3"], "bg.selected": I["900"], "border.subtle": K["3"], "border.strong": K["4"], "border.control": N["600"],
  "text.primary": N["100"], "text.secondary": N["300"], "text.muted": N["400"], "text.disabled": N["700"],
  "accent.solid": I["600"], "accent.solid.hover": I["700"], "accent.subtle": I["950"], "accent.text": I["300"], "text.on-accent": "#ffffff",
  "focus.ring": I["400"], "mention.bg": I["900"], "mention.text": I["200"],
  "success": G["500"], "success.text": G["400"], "warning": A["400"], "warning.text": A["300"], "danger": R["500"], "danger.text": R["400"], "danger.solid": R["600"], "danger.solid.hover": R["700"], "text.on-danger": "#ffffff",
  "presence.online": G["500"], "presence.idle": A["400"], "presence.dnd": R["500"], "presence.offline": N["600"],
  "avatar.1": "#9f4d48", "avatar.2": "#915c08", "avatar.3": "#3b793f", "avatar.4": "#007b82", "avatar.5": "#3a6aa7", "avatar.6": "#7c5598", "text.on-avatar": "#ffffff",
  "shimmer": "#ffffff0f",
 },
}
# high contrast = dark base with stronger text/borders
T["high-contrast"] = dict(T["dark"], **{"bg.app":"#000000","bg.sidebar":"#000000","bg.raised":K["1"],"text.primary":"#ffffff","text.secondary":N["100"],
  "text.muted":N["200"],"border.subtle":N["600"],"border.strong":N["400"],"border.control":N["300"],"accent.text":I["200"],"focus.ring":I["300"],
  "success.text":G["300"],"warning.text":A["200"],"danger.text":R["300"],"accent.solid":I["400"],"text.on-accent":"#000000","mention.text":I["100"],"presence.offline":N["500"],"accent.solid.hover":I["300"],"danger.solid":R["300"],"danger.solid.hover":R["200"],"text.on-danger":"#000000",
  "avatar.1":"#70312e","avatar.2":"#663d00","avatar.3":"#245427","avatar.4":"#00555b","avatar.5":"#234877","avatar.6":"#56386c","shimmer":"#ffffff1a"})
json.dump(T, open("tokens.json","w"), indent=1)
# (fg, bg, min) pairs that must hold
checks = [("text.primary","bg.app",4.5),("text.primary","bg.sidebar",4.5),("text.primary","bg.raised",4.5),("text.secondary","bg.app",4.5),
 ("text.secondary","bg.sidebar",4.5),("text.muted","bg.app",4.5),("text.muted","bg.sidebar",4.5),("text.primary","bg.selected",4.5),("text.primary","bg.hover",4.5),
 ("accent.text","bg.app",4.5),("text.on-accent","accent.solid",4.5),("text.on-accent","accent.solid.hover",4.5),("mention.text","mention.bg",4.5),
 ("success.text","bg.app",4.5),("warning.text","bg.app",4.5),("danger.text","bg.app",4.5),
 ("text.on-danger","danger.solid",4.5),("text.on-danger","danger.solid.hover",4.5),
 ("text.on-avatar","avatar.1",4.5),("text.on-avatar","avatar.2",4.5),("text.on-avatar","avatar.3",4.5),("text.on-avatar","avatar.4",4.5),("text.on-avatar","avatar.5",4.5),("text.on-avatar","avatar.6",4.5),
 ("border.control","bg.app",3.0),("focus.ring","bg.app",3.0),("accent.solid","bg.app",3.0),("presence.online","bg.sidebar",3.0),
 ("presence.idle","bg.sidebar",3.0),("presence.dnd","bg.sidebar",3.0),("presence.offline","bg.sidebar",3.0)]
fails=0
for theme, t in T.items():
    need = 7.0 if theme=="high-contrast" else None
    print(f"\n== {theme}")
    for fg,bg,mn in checks:
        m = (7.0 if mn==4.5 else 4.5) if need else mn
        v = cr(t[fg],t[bg]); ok = v>=m; fails += not ok
        print(f"  {'✓' if ok else '✗'} {fg:<20} on {bg:<12} {v:5.2f}:1 (min {m})")
print("\nFAILS:", fails)
