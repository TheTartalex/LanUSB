# Modellini delle famiglie di periferiche USB più diffuse. Disegni nostri, senza
# loghi: si riconoscono dalla forma. Si usa da modelli.py, che ha gli attrezzi.
from __main__ import *
from __main__ import _attrezzi
globals().update(_attrezzi)
COLORI.update({'luce': '#ffffff', 'rossoled': '#ff4a3d', 'neve': '#eef3ff', 'perla': '#b9c6e4', 'pece': '#1f2638', 'petrolio': '#1d6f8c', 'verdino': '#39c58b', 'cobalto': '#2f55d4', 'crema': '#efe6d2', 'neroxb': '#171a21', 'zigrino': '#262a33', 'argento': '#aeb6c6', 'neroluc': '#0d0f14', 'puntini': '#1d2029', 'rossoar': '#ff5530'})
LUCE.update({'luce': 1.6, 'rossoled': 1.4})

# ---- attrezzi in più
def posa(f, rx=0, ry=0, rz=0, loc=(0, 0, 0)):             # disegna con f() e poi inclina tutto
    prima = set(bpy.data.objects); f(); nuovi = set(bpy.data.objects) - prima; e = bpy.data.objects.new('posa', None)
    for o in nuovi:
        if not o.parent: o.parent = e
    bpy.context.collection.objects.link(e); e.rotation_euler = [math.radians(a) for a in (rx, ry, rz)]; e.location = loc; return e
def curva(P, n=8):                                         # punti di una linea chiusa morbida
    F = []; k = len(P)
    for i in range(k):
        a, b, c, d = (Vector((*P[(i + j) % k], 0)) for j in (-1, 0, 1, 2))
        F += [.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3) for t in (q / n for q in range(n))]
    return F
def sagoma(meta, z, h, m, edge=.6, k=1, intero=False, liscia=True):      # contorno (di base solo la metà destra) → solido dagli spigoli tondi
    import bmesh
    P = [(x * k, y * k) for x, y in meta]; P = P if intero else P + [(-x, y) for x, y in reversed(P) if x > .01]
    bm = bmesh.new(); f = bm.faces.new([bm.verts.new((q.x, q.y, z)) for q in (curva(P) if liscia else [Vector((*q, 0)) for q in P])])
    if f.normal.z > 0: f.normal_flip()
    g = bmesh.ops.extrude_face_region(bm, geom=[f]); bmesh.ops.translate(bm, vec=(0, 0, h), verts=[v for v in g['geom'] if isinstance(v, bmesh.types.BMVert)]); bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new('s'); bm.to_mesh(me); bm.free(); o = bpy.data.objects.new('s', me); bpy.context.collection.objects.link(o); finish(o, m, 0)
    b = o.modifiers.new('b', 'BEVEL'); b.width = min(edge, .48 * h); b.segments = 6; b.limit_method = 'ANGLE'; b.angle_limit = math.radians(50); b.harden_normals = True; return o
def piedi(w, d, z=.1, r=.45, y=0): [cyl(sx * w, y + sy * d, z, r, .3, 'gomma') for sx in (-1, 1) for sy in (-1, 1)]
def fessure(x, y, n, p, z, h, m='grigio'): [box(sx * x, y + i * p, z, .08, p * .5, h, m, .02) for i in range(n) for sx in (-1, 1)]
def led(x, y, z, n=3, p=.5, r=.13, col=('verde', 'ledblu', 'grigio', 'oro')): [ball(x + i * p, y, z, r, col[i % len(col)], (1, .5, 1)) for i in range(n)]
def display(x, y, z, w, h, acceso=True): slab_f(x, y, z, w, h, .14, .2, 'vetro', .03); acceso and slab_f(x, y - .09, z, w * .82, h * .72, .06, .12, 'schermo', .01)
def spina(y=-5, z=.3, w=2.6, m='acciaio'):                 # spina USB-A verso chi guarda
    box(0, y, z, w, 3, w * .4, m, .06); [box(sx * w * .23, y - .45, z + w * .4 - .02, w * .19, .55, .06, 'gomma', .01) for sx in (-1, 1)]; box(0, y - 1.5, z + .2, w * .84, .1, w * .22, 'gomma', .02)
def cavo(x, y, z, m='antracite', t=.2): tube([(x, y, z), (x, y + 1.6, z), (x + .6, y + 2.6, .4), (x + 2.2, y + 3, .24), (x + 3.4, y + 2.2, .24)], t, m, True)
def runa(x, y, z, k, t):                                    # simbolo Bluetooth piatto
    for a, b in zip(RUNE, RUNE[1:]): d = Vector(b) - Vector(a); o = box(0, 0, 0, d.length * k + t, t, .05, 'simbolo', .005); o.location = (x + (a[0] + b[0]) / 2 * k, y + (a[1] + b[1]) / 2 * k, z); o.rotation_euler = (0, 0, math.atan2(d.y, d.x))
def obiettivo(x, y, z, r, anello='cromo'): cyl(x, y, z, r, .4, anello, 'y', .1); cyl(x, y - .16, z, r * .82, .26, 'gomma', 'y', .05); ball(x, y - .14, z, r * .62, 'lente', (1, .4, 1)); ball(x - r * .22, y - .14 - r * .24, z + r * .24, r * .15, 'cromo', (1, .4, 1))
def rotolo(x, y, z, r, L): cyl(x, y, z, r, L, 'carta', 'x', .05); [cyl(x + s * (L / 2 + .15), y, z, r * .42, .4, 'antracite', 'x', .05) for s in (-1, 1)]
def cavalletto(w, h, y=0, m='antracite'):                  # gambe delle stampanti di grande formato
    for s in (-1, 1): box(s * w, y, .7, .55, .9, h, m, .08); box(s * w, y, .45, .6, 4.6, .4, m, .1); [cyl(s * w, y + k * 2, .3, .32, .3, 'gomma', 'x') for k in (-1, 1)]
    box(0, y + .3, 1.6, 2 * w, .4, .4, m, .06)

# ---- stampanti
def canon_pro():                                           # imagePROGRAF PRO da tavolo: larga, nera, lucida
    box(0, .2, .2, 14, 7.4, 4.3, 'nero', .3); slab(0, .2, 4.45, 13.6, 7, .32, .7, 'pece', .08); slab_f(0, -3.56, 3.9, 13.2, .5, .16, .2, 'antracite', .04)
    box(0, 3.3, 4.7, 9.6, .3, 3, 'antracite', .06, (-.25, 0, 0)); box(0, 3, 5, 8.8, .06, 3.6, 'carta', .02, (-.25, 0, 0))
    slab_f(-.4, -3.6, 1.75, 10.6, 1.6, .2, .25, 'gomma', .04); slab(-.4, -5, .75, 10.2, 3.4, .22, .5, 'antracite', .05); foto(-.4, 8.2, [(-3.5, 1.8), (-4.6, 1.72), (-5.8, 1.45), (-6.8, 1.1)])
    display(5.7, -3.62, 2.9, 1.6, 1.1); slab_f(-6.55, -3.6, 2.2, .2, 3, .1, .08, 'rosso', .03); led(5.2, -3.62, 1.8, 2)
def canon_large():                                         # imagePROGRAF TM / GP / PRO grande formato
    cavalletto(5.2, 4.8); box(0, .2, 5.4, 14.4, 5, 3, 'nero', .3); slab(-.6, .1, 8.35, 11.6, 4.4, .3, 1, 'antracite', .1); box(6.3, .2, 5.5, 2, 5.1, 3.5, 'pece', .2)
    slab_f(-.8, -2.4, 7.4, 11, 1.2, .2, .3, 'vetro', .04); slab_f(-.8, -2.44, 6.1, 11, .5, .2, .15, 'gomma', .03); posa(lambda: display(0, 0, 0, 1.6, 1.1), -35, loc=(6.3, -2, 9.1))
    rotolo(-.6, 2.6, 8.9, 1, 10); foto(-.8, 8.6, [(-2.2, 6.1), (-3, 5.9), (-3.4, 4.8), (-3.5, 3.2), (-3.3, 1.8)]); slab_f(-7.1, -2.38, 6.9, .2, 2, .1, .08, 'rosso', .03)
def canon_selphy():                                        # SELPHY: piccola, con il cassetto davanti
    slab(0, 1, .2, 10.4, 7.6, 4.4, 1, 'neve', .25); slab(-1.6, 1, 4.6, 6, 6, .16, .8, 'perla', .05); posa(lambda: display(0, 0, 0, 3, 2), -62, loc=(3, .2, 4.95)); [cyl(1.9 + i * .8, 3.3, 4.7, .27, .2, 'grigio') for i in range(3)]
    slab_f(-.6, -2.82, 2.2, 7.6, 2.2, .16, .3, 'gomma', .04); box(-.6, -5, .6, 6.8, 5.4, 1.15, 'perla', .12); box(-.6, -5.2, 1.7, 5.9, 4.6, .1, 'antracite', .03); foto(-.6, 5.2, [(-2.6, 2.6), (-3.8, 2.5), (-5.2, 2.25), (-6.6, 2.1)])
def canon_laser():                                         # i-SENSYS multifunzione
    box(0, 0, .2, 11, 10, 6.6, 'bianco', .25); box(0, 0, 6.9, 11, 10, .5, 'antracite', .06); box(0, .4, 7.5, 11, 9.4, 1.5, 'neve', .2); box(-1, 1, 9, 8, 6.6, 1.2, 'perla', .25); box(-1, -.6, 10.2, 6.4, 4.6, .12, 'antracite', .03, (.12, 0, 0))
    slab_f(-.6, -4.95, 5.7, 8.4, 1.4, .3, .2, 'gomma', .04); box(-.6, -4.6, 5.15, 6.4, 1.2, .1, 'carta', .02); slab_f(0, -5.02, 2.6, 10, .1, .1, .04, 'grigio', .01); slab_f(0, -5.02, 1.4, 4, .4, .14, .15, 'grigio', .03); posa(lambda: display(0, 0, 0, 3.6, 1.5), -30, loc=(3, -5.4, 7.8)); piedi(4.6, 4)
def hp_designjet():                                        # DesignJet: plotter con rotolo e raccoglitore
    cavalletto(5, 4.6, 0, 'grigio'); box(0, .2, 5.2, 14.2, 4.6, 2.5, 'antracite', .4); slab(0, .2, 7.7, 13.4, 4, .35, 1.2, 'neve', .12); box(-6.3, .1, 5.2, 1.9, 4.9, 2.9, 'neve', .3); box(6.3, .1, 5.2, 1.9, 4.9, 2.9, 'neve', .3)
    slab_f(0, -2.2, 6.7, 10.2, 1, .2, .3, 'fume', .04); posa(lambda: display(0, 0, 0, 1.5, 1.1), -40, loc=(6.3, -1.7, 8.5)); rotolo(0, 2.5, 8.2, .95, 10); foto(0, 8.8, [(-2.1, 5.7), (-2.9, 5.5), (-3.3, 4.3), (-3.3, 2.9), (-3, 1.6)])
    tube([(-4.8, -2.6, 1.2), (4.8, -2.6, 1.2)], .16, 'ledblu')
def hp_laser():                                            # LaserJet: compatta, bianca con la fascia scura
    box(0, 0, .2, 10.4, 10, 3.2, 'neve', .35); box(0, 0, 3.3, 10.4, 10, 3.6, 'neve', .5); slab(0, -.4, 6.85, 7.8, 7, .2, .8, 'perla', .06); box(0, .6, 6.9, 6.4, 4.4, .14, 'carta', .02, (.1, 0, 0)); box(0, 3.4, 6.6, 8.6, 2.6, 1, 'antracite', .3)
    slab_f(0, -5, 3.45, 10.2, .4, .16, .1, 'antracite', .03); slab_f(0, -5.02, 1.8, 8.6, 1.9, .16, .3, 'perla', .04); slab_f(0, -5.12, 2.3, 3, .34, .12, .12, 'antracite', .03); slab_f(3.7, -5, 5.6, 2, 1, .14, .3, 'vetro', .03); led(3.1, -5.1, 5.6, 3, .55); slab_f(-4.2, -5, 5.6, .3, 1, .1, .1, 'blu', .03); piedi(4.2, 4.2)
def hp_mfp():                                              # Color LaserJet / PageWide MFP alta
    for z, h in ((.3, 2.6), (3, 2.6)): box(0, 0, z, 10.8, 10, h, 'neve', .16); slab_f(0, -5.02, z + 1.7, 3.6, .36, .14, .14, 'antracite', .03)
    box(0, .1, 5.7, 10.8, 9.8, 3, 'neve', .25); box(-.6, -1.2, 8.75, 8.4, 7, .2, 'antracite', .05); box(-.6, -1.2, 8.95, 6.4, 5.4, .1, 'carta', .02); box(0, 3.9, 8.6, 10.8, 2, 2.2, 'neve', .2); box(5, .8, 8.6, .8, 6, 2.2, 'neve', .15)
    box(0, .2, 10.8, 10.8, 9.6, 1.1, 'antracite', .2); box(-.8, .6, 11.9, 8.2, 7.4, 1.1, 'neve', .3); posa(lambda: display(0, 0, 0, 3.2, 2), -32, loc=(3.4, -5.3, 11.2)); slab_f(-4.9, -5.02, 7.2, .3, 1.4, .1, .1, 'blu', .03); piedi(4.4, 4)
def hp_inkjet():                                           # Smart Tank / OfficeJet
    slab(0, .4, .2, 12.4, 8.2, 4.2, 1, 'neve', .25); slab(0, .5, 4.45, 12.4, 8, 1.1, 1, 'antracite', .2); slab(0, .8, 5.5, 9.8, 5.8, .1, .8, 'grafite', .03)
    box(3.9, -3.62, 1, 3.8, .5, 2.6, 'vetro', .1); [box(2.65 + i * .84, -3.95, 1.2, .6, .14, h, m, .04) for i, (m, h) in enumerate((('gomma', 1.9), ('azzurro', 1.5), ('corallo', 1.7), ('oro', 1.3)))]
    slab_f(-1.9, -3.7, 2.1, 7, 1.6, .2, .3, 'gomma', .04); slab(-1.9, -5, 1.2, 6.2, 3.2, .2, .5, 'perla', .05); box(-1.9, -4.9, 1.45, 5.2, 3, .05, 'carta', .02); box(0, 4, 4.8, 7.4, .4, 3.6, 'perla', .1, (-.3, 0, 0)); box(0, 3.7, 5.4, 6.4, .06, 4, 'carta', .02, (-.3, 0, 0)); display(-4.6, -3.7, 3.7, 1.8, .7)
def epson_photo():                                         # SureColor P700 / P900
    slab(0, .4, .2, 13.6, 7, 3.8, .8, 'pece', .2); slab(0, .4, 4, 13.2, 6.6, .3, .8, 'antracite', .08); posa(lambda: (slab_f(0, 0, 0, 4, 2.2, .16, .3, 'vetro', .04), slab_f(0, -.1, 0, 3.4, 1.7, .06, .2, 'schermo', .01)), -48, loc=(0, -2.1, 4.75))
    slab_f(0, -3.1, 1.9, 11.4, 1.7, .2, .3, 'gomma', .04); slab(0, -4.8, .7, 11, 3.6, .22, .4, 'antracite', .05); foto(0, 9, [(-3, 1.9), (-4.2, 1.8), (-5.5, 1.45), (-6.6, 1.05)]); tube([(-5.4, -3.22, 2.95), (5.4, -3.22, 2.95)], .07, 'luce')
    box(0, 3.4, 4, 10.4, .3, 3, 'antracite', .06, (-.3, 0, 0)); box(0, 3.1, 4.4, 9.4, .06, 3.4, 'carta', .02, (-.3, 0, 0))
def epson_large():                                         # SureColor P / T grande formato
    cavalletto(5, 4.6); box(0, .2, 5.2, 14.4, 5.4, 3.6, 'nero', .35); slab(.8, 0, 8.75, 11, 4.4, .25, .8, 'pece', .08); [box(sx * 6.4, .1, 5.3, 1.8, 5.7, 3.2, 'antracite', .25) for sx in (-1, 1)]
    slab_f(0, -2.6, 7.9, 10.4, 1.3, .2, .3, 'vetro', .04); slab_f(0, -2.62, 6.2, 10.4, .5, .2, .15, 'gomma', .03); display(5.9, -2.85, 7.6, 1.3, .9); led(-6.8, -2.85, 7.6, 3, .4, .12, ('oro', 'corallo', 'azzurro')); rotolo(.4, 2.9, 9.3, 1.05, 10)
    foto(0, 8.8, [(-2.4, 6.2), (-3.2, 6), (-3.6, 4.8), (-3.6, 3.2), (-3.3, 1.7)])
def epson_ecotank():                                       # EcoTank: vaschette trasparenti davanti
    box(0, .3, .2, 11.6, 8.6, 3.9, 'nero', .35); box(0, .4, 4.2, 11.6, 8.4, 1.1, 'nero', .3); slab(0, .6, 5.3, 9.6, 6.6, .1, .6, 'antracite', .03); box(3.9, -4.1, .5, 3.3, .7, 3, 'pece', .15)
    [(box(2.8 + i * .74, -4.55, .9, .54, .12, 2.2, 'fume', .04), box(2.8 + i * .74, -4.62, .95, .46, .1, h, m, .03)) for i, (m, h) in enumerate((('gomma', 1.8), ('azzurro', 1.4), ('corallo', 1.6), ('oro', 1.2)))]
    slab_f(-1.8, -4.1, 1.7, 6.6, 1.5, .2, .2, 'gomma', .04); slab(-1.8, -5.4, .8, 6, 3, .2, .4, 'antracite', .05); box(-1.8, -5.3, 1.05, 5, 2.8, .05, 'carta', .02); posa(lambda: display(0, 0, 0, 2.2, .9), -20, loc=(-3.8, -4.15, 3.5)); led(-1.8, -4.1, 3.5, 4, .5); box(0, 4.1, 4.6, 7.2, .3, 3.4, 'antracite', .06, (-.28, 0, 0)); box(0, 3.8, 5, 6.2, .06, 3.9, 'carta', .02, (-.28, 0, 0))
def brother_laser():                                       # laser compatta scura
    box(0, 0, .2, 10.8, 10, 5, 'grafite', .4); slab(0, -.6, 5.1, 8.8, 7.4, .3, .7, 'pece', .08); box(0, .4, 5.3, 6.6, 5, .14, 'carta', .02, (.12, 0, 0)); box(0, 3.9, 5, 9.8, 2, .9, 'antracite', .25)
    slab_f(0, -5, 1.4, 10, 2, .18, .3, 'antracite', .05); slab_f(0, -5.1, 1.9, 3.4, .4, .12, .14, 'gomma', .03); slab_f(0, -5, 3.3, 8.6, .9, .14, .2, 'ardesia', .04); slab_f(-3, -5, 4.5, 3, .6, .12, .2, 'vetro', .03); led(1.4, -5.05, 4.5, 4, .55); piedi(4.4, 4.2)
def label_printer():                                       # etichette: Zebra, Brother QL, Dymo
    slab(0, .3, .2, 7.6, 9, 3, .9, 'antracite', .3); slab(0, .8, 3.1, 7.6, 8, 3.4, 1.2, 'grafite', .7); slab_f(0, -3.3, 5.1, 4.8, 1.6, .2, .4, 'vetro', .05); slab_f(0, -4.2, 3.1, 5.4, .3, .4, .1, 'gomma', .03)
    box(0, -4.9, 2.75, 4.4, 1.9, .08, 'carta', .02, (.35, 0, 0)); [box(-1.5 + x, -5.2, 2.72 , w, .9, .06, 'gomma', .01, (.35, 0, 0)) for x, w in ((0, .3), (.55, .16), (.95, .42), (1.6, .2), (2, .3), (2.6, .16), (3, .3))]
    led(2.4, -4.25, 2, 2, .6, .17); slab_f(-2.3, -4.25, 2, 1, .5, .12, .2, 'verde', .03)
def receipt_printer():                                     # scontrini: Epson TM, Star
    slab(0, .3, .2, 7.4, 9.4, 4.4, .7, 'pece', .25); slab(0, 1.2, 4.6, 7.2, 6.8, 1.8, .9, 'nero', .5); slab(0, -2.7, 4.65, 6.4, .5, .14, .1, 'cromo', .03)
    foglio = [(0, -2.7, 4.6), (0, -2.8, 6.2), (0, -2.3, 7.6), (0, -1.2, 8.7)]
    for a, b in zip(foglio, foglio[1:]): d = Vector(b) - Vector(a); o = box(0, 0, 0, 5.4, .05, d.length + .06, 'carta', .01); o.data.transform(Matrix.Translation((0, 0, d.length / 2 - o.data.vertices[0].co.z * 0))); o.location = a; o.rotation_euler = (math.atan2(-d.y, d.z), 0, 0)
    [box(-.4 - .3 * (i % 2), -2.86, 5 + i * .34, 3.4 - .6 * (i % 2), .05, .12, 'grigio', .01, (.06, 0, 0)) for i in range(4)]; led(1.5, -4.45, 3.6, 3, .55); slab_f(-1.9, -4.44, 3.6, 1.2, .6, .12, .2, 'grigio', .03)
def card_printer():                                        # tessere: Evolis, Zebra ZC, Fargo
    slab(0, .6, .2, 7, 10.6, 6, 1, 'neve', .3); slab(0, 1, 6.2, 6.6, 9.4, .8, 1, 'petrolio', .25); slab_f(0, -4.75, 4.6, 4.8, .7, .16, .2, 'gomma', .04); slab_f(0, -4.75, 2, 5, 2, .16, .4, 'perla', .05); slab(0, -5.9, 1.2, 4.6, 2.4, .24, .4, 'perla', .06)
    box(.3, -5.9, 4.4, 4, 2.6, .1, 'cobalto', .03, (.12, 0, 0)); box(-.8, -6.2, 4.52, 1, 1.2, .06, 'bianco', .02, (.12, 0, 0)); box(1.2, -5.9, 4.53, 1.3, .2, .06, 'oro', .02, (.12, 0, 0)); led(1.6, -4.75, 5.6, 3, .5)
def mitsubishi_photo():                                    # CP-D70 / D80 / D90
    box(0, .4, .2, 9.8, 11, 5.8, 'ardesia', .16); slab(0, .6, 6, 8.8, 9.6, .14, .5, 'antracite', .04); slab_f(0, -5.16, 3, 9, 5, .2, .2, 'grafite', .05); slab_f(0, -5.3, 4.7, 6.8, .6, .14, .12, 'gomma', .03); foto(0, 5.8, [(-5, 4.7), (-6, 4.64), (-7.2, 4.3), (-8.2, 3.6), (-8.9, 2.7)])
    slab_f(0, -5.3, 2.4, 6.6, 2.4, .16, .2, 'antracite', .04); slab_f(0, -5.4, 3.3, 2.4, .3, .1, .1, 'gomma', .02); led(-4, -5.3, 5.2, 3, .4, .12, ('verde', 'oro', 'rosso')); slab_f(-4.2, -5.28, 1, .7, .7, .14, .14, 'gomma', .03); fessure(4.92, 1, 8, .55, 2, 2.6, 'nero'); piedi(4.2, 4.4)
def citizen_photo():                                       # Citizen CX / CY, DNP RX1 e DS40: cubo con sportello grande
    box(0, .4, .2, 9.4, 10, 7.4, 'antracite', .2); slab(0, .6, 7.6, 8.2, 8.6, .16, .7, 'grafite', .05); slab_f(0, -4.68, 2.9, 8.8, 5, .2, .3, 'nero', .06); slab_f(0, -4.82, 4.7, 3, .4, .14, .16, 'grigio', .04)
    slab_f(0, -4.7, 6.3, 6.6, .56, .18, .12, 'gomma', .03); foto(0, 5.6, [(-4.5, 6.3), (-5.6, 6.24), (-6.9, 5.8), (-7.9, 5), (-8.5, 4)]); led(3, -4.7, 7, 3, .4, .12); fessure(4.72, 1, 8, .5, 3, 3, 'gomma'); piedi(4, 4)
def hiti_photo():                                          # HiTi: alta e stretta
    slab(0, .3, .2, 7.6, 8.8, 9, .8, 'neve', .3); slab_f(0, -4.12, 6.2, 6.6, 4.8, .18, .6, 'pece', .06); slab_f(0, -4.12, 1.9, 6.6, 2.6, .18, .5, 'perla', .05); display(1.6, -4.25, 7.6, 2.2, 1); led(-2.2, -4.25, 7.6, 3, .5)
    slab_f(0, -4.24, 5, 5.6, .5, .12, .12, 'gomma', .03); foto(0, 4.9, [(-4, 5), (-5.1, 4.94), (-6.2, 4.5), (-7, 3.7), (-7.5, 2.7)]); slab(0, .5, 9.2, 5.6, 6, .14, .8, 'corallo', .05); piedi(3, 3.4)
def fuji_lab():                                            # Frontier DX100 / DE100: dry lab da banco
    box(0, .6, .2, 11.4, 9.4, 8.4, 'neve', .3); slab(0, .8, 8.55, 10, 7.6, .2, .9, 'perla', .06); slab_f(0, -4.12, 5.9, 10.8, 5, .18, .4, 'antracite', .05); slab_f(0, -4.12, 1.75, 10.8, 2.7, .18, .3, 'neve', .05); slab_f(0, -4.24, 2.5, 3.4, .4, .12, .14, 'grigio', .03)
    slab_f(-.6, -4.26, 5.2, 7.6, .6, .14, .14, 'gomma', .03); slab(-.6, -5.6, 3.3, 7.4, 3, .24, .5, 'grigio', .06); foto(-.6, 6.2, [(-4, 5.2), (-5, 5.12), (-6, 4.7), (-6.8, 4)]); slab_f(4.4, -4.26, 7.4, 1.5, .9, .12, .2, 'vetro', .03); led(3.9, -4.36, 7.4, 3, .45, .13); tube([(-5, -4.22, 8), (1.8, -4.22, 8)], .08, 'verdino'); piedi(4.8, 3.8, .1, .5, .5)
def sinfonia_photo():                                      # Sinfonia / Shinko / Fujifilm ASK
    box(0, .4, .2, 8.8, 11, 5, 'perla', .2); box(0, .4, 5.2, 8.8, 11, 1.6, 'neve', .3); slab_f(0, -5.16, 3, 8, 3.8, .2, .4, 'antracite', .06); slab_f(0, -5.3, 4.3, 6.2, .5, .14, .12, 'gomma', .03); foto(0, 5.3, [(-5, 4.3), (-6, 4.25), (-7.2, 3.9), (-8.1, 3.2), (-8.7, 2.3)])
    slab_f(0, -5.32, 2.2, 5.4, 1.4, .1, .2, 'grafite', .03); slab_f(0, -5.16, 6, 4, .5, .1, .2, 'cobalto', .03); led(2.8, -5.16, 6, 3, .4, .12); fessure(4.42, 1.4, 7, .55, 1.6, 2.4); piedi(3.6, 4.4)
def office_copier():                                       # multifunzione da ufficio a pavimento
    for z in (.7, 3.1, 5.5): box(0, 0, z, 9, 9, 2.3, 'neve', .12); slab_f(0, -4.52, z + 1.5, 3, .34, .12, .12, 'antracite', .03)
    box(0, 0, 7.9, 9, 9, 2.6, 'neve', .2); box(-.4, -.4, 10.55, 7.6, 7.6, .25, 'antracite', .05); box(-.4, -.2, 10.8, 5, 6, .12, 'carta', .02); box(0, 3.7, 10.5, 9, 1.6, 2.2, 'perla', .15); box(-4.1, 0, 10.5, .8, 7, 2.2, 'perla', .12)
    box(0, 0, 12.7, 9.4, 9, 1, 'antracite', .15); box(-.4, .5, 13.7, 8.2, 7.6, 1.5, 'neve', .35); box(-.6, -.4, 15.1, 5.6, 5, .12, 'grigio', .03, (.14, 0, 0)); posa(lambda: display(0, 0, 0, 3.6, 2.2), -28, loc=(3.6, -5.2, 13)); [cyl(sx * 3.6, sy * 3.4, .35, .35, .4, 'gomma', 'x') for sx in (-1, 1) for sy in (-1, 1)]

# ---- scanner
def lastra(w, d, h, corpo, bordo='grigio'): slab(0, 0, .2, w, d, h, .7, corpo, .16); box(0, .1, h + .18, w - 1.2, d - 1.6, .06, bordo, .02)
def epson_v600():                                          # Perfection V: coperchio alto con l'illuminatore per pellicole
    slab(0, 0, .2, 10, 15, 2.8, .7, 'nero', .2); box(0, .3, 3.05, 9.6, 14, .16, 'cromo', .03); slab(0, .3, 3.2, 10, 14.4, 2.9, .8, 'pece', .45); slab(0, .8, 6.05, 3.6, 11, .3, .6, 'antracite', .1); slab_f(-2.6, -7.5, 1.8, 3.4, .8, .14, .3, 'grafite', .04); led(-3.6, -7.6, 1.8, 4, .66, .18); slab_f(3.2, -7.5, 1.8, 1.6, .5, .1, .15, 'cromo', .03); tube([(-3.6, -7.44, 3.12), (3.6, -7.44, 3.12)], .06, 'ledblu')
def epson_a3():                                            # Expression XL: piano A3
    box(0, 0, .2, 15, 11.4, 2.6, 'perla', .25); box(0, 0, 2.95, 14.2, 10.6, .16, 'grafite', .03); box(0, .1, 3.1, 15, 11.2, 1.8, 'neve', .45); slab(0, 0, 4.9, 12, 8, .14, .8, 'perla', .05); slab_f(5.2, -5.75, 1.5, 3, 1, .14, .3, 'antracite', .04); led(4.4, -5.86, 1.5, 3, .75, .2); slab_f(-5, -5.75, 1.5, 2.6, .4, .1, .12, 'cobalto', .03); piedi(6.4, 4.6)
def alimentatore(corpo, vassoio, w=9.6, accento='ledblu'):  # scanner per documenti: carta sopra, uscita davanti
    slab(0, .6, .2, w, 5.4, 4.6, .9, corpo, .35); posa(lambda: (slab_f(0, 0, 2.2, w - 1.4, 5, .3, .5, vassoio, .08), box(0, -.25, .4, w - 2.8, .06, 5.4, 'carta', .02)), -22, loc=(0, 1.8, 4)); posa(lambda: slab_f(0, 0, 0, w - .8, 2.2, .3, .5, corpo, .08), -38, loc=(0, -1.6, 3.9))
    slab_f(0, -2.2, 1.1, w - 2, .8, .16, .2, 'gomma', .04); slab(0, -3.8, .3, w - 2.2, 3.4, .2, .5, vassoio, .05); box(0, -3.9, .55, w - 3.4, 3, .05, 'carta', .02); [box(-.6, -5 + i * .6, .6, 3.4, .18, .03, 'azzurro', .01) for i in range(4)]; cyl(w / 2 - 1.3, -2.25, 2.4, .42, .3, accento, 'y', .06)
def epson_doc(): alimentatore('pece', 'antracite', 9.8)
def canon_dr(): alimentatore('antracite', 'perla', 9.4, 'verde'); slab_f(-3.6, -2.2, 2.4, .9, 1.1, .12, .1, 'rosso', .03)
def scansnap(): alimentatore('neve', 'perla', 9.4); posa(lambda: display(0, 0, 0, 3, 1.5), -38, loc=(0, -1.85, 3.95))
def nikon_coolscan():                                      # Coolscan: torretta con la fessura per la diapositiva
    box(0, 1, .2, 5, 13, 9, 'pece', .22); slab_f(0, -5.52, 4.7, 4.4, 8.4, .2, .4, 'antracite', .05); slab_f(0, -5.66, 5.6, 3.4, 3.6, .16, .3, 'nero', .04); box(0, -5.9, 4.6, .5, 1, 2.2, 'gomma', .05); posa(lambda: (box(0, 0, 0, 2.4, 2.4, .24, 'bianco', .05), box(0, -.0, .2, 1.6, 1.1, .1, 'azzurro', .02)), 0, 90, 0, (0, -6.7, 5.7))
    cyl(1.3, -5.7, 1.4, .3, .2, 'verde', 'y', .05); slab_f(-1.6, -5.62, 8.3, .8, .8, .1, .15, 'oro', .03); fessure(2.52, 2, 8, .5, 5, 2.6, 'antracite'); piedi(1.9, 5.4, .1, .35, 1)
def canon_lide():                                          # CanoScan LiDE: sottile
    slab(0, 0, .2, 10, 14.4, 1, .8, 'pece', .15); slab(0, .1, 1.25, 10, 14.2, .75, .8, 'nero', .2); slab(0, .6, 2, 8.6, 12, .06, .6, 'grafite', .02); [cyl(-3.3 + i * 1.1, -7.24, .7, .3, .16, 'cromo' if i else 'verde', 'y', .04) for i in range(5)]; slab(3.2, -6, 1.98, 1.8, .5, .06, .12, 'grigio', .02); cavo(-3, 7, .6)
def canon_scan9000():                                      # CanoScan 8800F / 9000F
    slab(0, 0, .2, 10.4, 15, 3, 1.1, 'nero', .3); box(0, .2, 3.15, 9.6, 14, .14, 'cromo', .03); slab(0, .3, 3.25, 10.4, 14.4, 2.2, 1.1, 'pece', .7); slab(0, 2.4, 5.4, 5, 7, .12, .7, 'grafite', .04); posa(lambda: [ball(-3 + i * 1, 0, 0, .3, 'ledblu' if i == 3 else 'grigio', (1, .4, 1)) for i in range(7)], 0, loc=(0, -7.5, 2.1))
def hp_scanjet():                                          # ScanJet Pro: piano con alimentatore sopra
    box(0, 0, .2, 10.6, 13, 2.8, 'neve', .35); box(0, .2, 3, 10.4, 12.6, .3, 'antracite', .05); box(0, .2, 3.35, 10.6, 12.8, 1.5, 'neve', .35); slab(-1.8, .8, 4.8, 6.4, 9, 1.9, .9, 'antracite', .4); slab(2.2, .8, 4.8, 5.4, 7.4, .5, .5, 'perla', .1); box(2.6, .8, 5.3, 4.4, 6, .2, 'carta', .03); [box(3, -1.2 + i * .9, 5.5, 2.4, .2, .03, 'azzurro', .01) for i in range(4)]; slab_f(2.6, -6.55, 1.7, 3.8, 1.1, .16, .4, 'vetro', .04); led(1.6, -6.66, 1.7, 4, .65, .17); slab_f(-4.2, -6.52, 1.7, .3, 1, .1, .1, 'blu', .03)
def plustek_film():                                        # OpticFilm, Reflecta: porta-pellicola che attraversa
    slab(0, .6, .2, 6, 12, 5.6, 1.6, 'nero', .5); slab_f(0, -5.45, 3, 4.4, 4, .16, .8, 'antracite', .05); box(0, .4, 2.6, 13.4, 3, .4, 'gomma', .06); [(box(-5.7 + i * 1.5, .4, 2.98, 1.1, 1.5, .06, 'arancio' if i % 2 else 'corallo', .02)) for i in range(2)]; [(box(4.2 + i * 1.5, .4, 2.98, 1.1, 1.5, .06, 'arancio' if i % 2 else 'corallo', .02)) for i in range(2)]; ball(0, -5.6, 4, .3, 'ledblu', (1, .5, 1)); [cyl(-.8 + i * 1.6, -5.56, 2.2, .36, .16, 'grigio', 'y', .05) for i in range(2)]
def noritsu_ls():                                          # Noritsu LS-600 / LS-1100
    slab(0, .4, .3, 9, 9, 11.4, .9, 'neve', .5); slab(0, .4, 11.7, 7.4, 7.4, .3, .9, 'perla', .1); slab_f(0, -4.16, 5, 8, 4.4, .2, .4, 'perla', .06); slab_f(-.2, -4.3, 5, 6, 3, .2, .3, 'gomma', .05); box(-.2, -5, 3.5, 5, 2, 1.4, 'antracite', .16); box(-.2, -5.2, 4.9, 4.2, .9, .3, 'grafite', .05); tube([(-3, -5.3, 5.05), (2.6, -5.3, 5.05)], .05, 'arancio'); box(-.2, -5.3, 5.18, 4.6, .55, .05, 'arancio', .01)
    slab_f(2.8, -4.16, 2, 2, .4, .08, .1, 'cobalto', .02); led(-3.4, -4.18, 2, 2, .5, .15); piedi(3.6, 3.6, .15, .5, .4)
def noritsu_hs():                                          # Noritsu HS-1800: testa grande, colonna scura, piano sporgente
    slab(0, 0, .2, 8.4, 10.6, 2, .8, 'neve', .25); box(0, 3, 2, 7.6, 4.4, 7, 'neve', .3); box(0, .4, 2.2, 5, 2.4, 6.4, 'fume', .1); slab(0, 1, 8.2, 8.4, 9, 4.6, 1, 'neve', .6); slab_f(0, -3.52, 10.4, 7.6, 2.4, .16, .5, 'perla', .05); slab(0, 1.4, 12.8, 6, 6, .3, 1, 'perla', .1)
    box(0, -2.8, 2.2, 6.6, 4, 1.1, 'pece', .18); box(.2, -3, 3.3, 4.6, 1.4, .5, 'antracite', .08); box(.2, -3, 3.84, 6.2, .8, .05, 'arancio', .01); led(-2.8, -5, 1.3, 3, .5, .15); cyl(0, -1, 7.8, 1.3, 1, 'antracite'); [cyl(2.8, -4.2 + i * .7, 3.4, .22, .3, 'grigio') for i in range(2)]
def agfa_scan():                                           # SnapScan: piano chiaro con il frontale curvo
    slab(0, 0, .2, 10.4, 14.6, 2.4, 1.6, 'crema', .3); slab(0, .5, 2.65, 9.8, 13, 1.1, 1.4, 'neve', .4); slab(0, .8, 3.72, 6, 8, .1, 1.6, 'perla', .03); slab(0, -6.4, 2.58, 6, 1.3, .16, .6, 'rosso', .05); [cyl(-1.8 + i * 1.2, -6.4, 2.8, .36, .16, 'neve', 'z', .05) for i in range(4)]; slab_f(3.6, -7.3, 1.5, 1.6, .4, .08, .12, 'grigio', .02); cavo(-2.6, 7, 1, 'grigio')
def overhead_scan():                                       # CZUR, SV600: dall'alto
    slab(0, 3.4, 0, 6, 3.4, .8, 1.2, 'pece', .2); tube([(0, 4, .8), (0, 4.2, 5), (0, 4.2, 8.6), (0, 3, 9.9), (0, .4, 10)], .5, 'antracite', True); slab(0, -.6, 9.4, 4.4, 3.4, 1.1, 1, 'pece', .35); cyl(0, -.6, 9.35, .8, .3, 'cromo'); tube([(-1.8, -.6, 9.3), (-1, -.6, 9.3)], .16, 'luce'); tube([(1, -.6, 9.3), (1.8, -.6, 9.3)], .16, 'luce')
    slab(0, -2.8, 0, 12, 7.6, .14, .3, 'nero', .03); [box(s * 2.2, -2.8, .2, 4.2, 5.8, .5, 'carta', .08, (0, s * -.07, 0)) for s in (-1, 1)]; [box(s * 2.2, -4.6 + i * .7, .86, 2.9, .2, .04, 'grigio', .01, (0, s * -.07, 0)) for s in (-1, 1) for i in range(5)]
def portable_scan():                                       # portatili: Brother DS, Epson DS-70, Canon P
    slab(0, 0, .6, 13, 3, 2, .9, 'neve', .5); slab(0, -.1, 2.55, 11.6, .5, .1, .15, 'gomma', .02); box(0, 2.6, 1.4, 9, 5, .06, 'carta', .02, (.25, 0, 0)); box(0, -3, 1.05, 9, 3.6, .06, 'carta', .02, (.1, 0, 0)); [box(-.8, -4.2 + i * .6, 1.02 + i * .06, 5.6, .18, .05, 'azzurro', .01, (.1, 0, 0)) for i in range(4)]; slab(5.4, .2, 2.58, .9, .9, .1, .4, 'ledblu', .03); cavo(-5.6, 1, 1.4)
def barcode_gun():                                         # lettore di codici a pistola sulla basetta, con un'etichetta davanti
    def fianco(P, sp, m, e): o = sagoma([(-y, z) for y, z in P], -sp / 2, sp, m, e, 1, True); o.rotation_euler = (math.pi / 2, 0, -math.pi / 2); return o
    fianco([(-3.9, 12), (-1.4, 12.7), (1.6, 12.6), (3.7, 11.7), (4.3, 10.2), (4, 8.6), (4.3, 6.2), (4.9, 3.4), (5, 1.2), (3.6, .8), (2.3, 1.2), (2, 3.4), (1.5, 6), (.6, 7.7), (-1.4, 8.3), (-3.9, 8.2)], 3, 'nero', 1.1)
    fianco([(-3.4, 11.7), (-1.2, 12.9), (1.7, 12.85), (3.6, 12), (4.4, 10.6), (2.6, 10.9), (0, 11)], 2.3, 'perla', .5)
    slab_f(0, -4.3, 10.1, 4.5, 4.7, 1.7, 1, 'pece', .4); slab_f(0, -5.16, 10.1, 3.6, 3.4, .16, .6, 'gomma', .04); slab_f(0, -5.25, 9.7, 2.8, 1.5, .1, .3, 'rossoled', .02); [ball(s * 1.25, -5.22, 11.2, .22, 'neve', (1, .4, 1)) for s in (-1, 1)]
    fianco([(.9, 7.6), (1.6, 6.9), (1.7, 5.4), (1.3, 4.6), (.5, 5), (.3, 6.4)], 1.2, 'arancio', .4); ball(0, 1, 12.95, .32, 'verde', (1, 1, .5))
    slab(0, 3.2, 0, 7, 7.4, 1.1, 2.4, 'pece', .3); slab(0, 3.5, 1, 4.2, 4.6, .9, 1.6, 'antracite', .3)
    slab(0, -5.6, 0, 7.6, 4.2, .16, .3, 'bianco', .04); x = -2.9
    for w, v in ((.34, .2), (.14, .2), (.5, .24), (.2, .2), (.34, .16), (.14, .22), (.5, .2), (.2, .24), (.14, .18), (.44, .2), (.2, .2)): box(x + w / 2, -5.6, .16, w, 2.7, .05, 'gomma', .005); x += w + v
    box(0, -5.6, .24, 7, .16, .05, 'rossoled', .01)
def film_digitizer():                                      # digitalizzatori con schermo (pellicole e diapositive)
    slab(0, .4, .2, 8, 7.4, 4.6, 1.2, 'neve', .4); posa(lambda: (slab_f(0, 0, 0, 7.4, 4.8, .5, .7, 'pece', .12), slab_f(0, -.28, .1, 6.4, 3.9, .08, .3, 'schermo', .02), ball(1.6, -.3, .9, .6, 'oro', (1, .15, 1)), slab_f(-.8, -.32, -1.2, 4.4, 1, .06, .4, 'verdino', .02)), -30, loc=(0, -1.4, 5.6)); box(0, .8, 1.6, 11.6, 2.4, .35, 'gomma', .06); [box(s * 5, .8, 1.94, 1, 1.4, .05, 'arancio', .02) for s in (-1, 1)]; [cyl(-1.5 + i * 1, -3.35, 1.4, .3, .2, 'grigio' if i else 'oro', 'y', .05) for i in range(4)]

# ---- controller: contorni veri, in piedi verso chi guarda
def levetta(x, y, z, r=.85, sopra='grafite'): cyl(x, y, z, r * 1.12, .3, 'gomma', 'z', .08); cyl(x, y, z + .5, r * .5, .9, 'nero'); cyl(x, y, z + 1, r, .36, 'antracite', 'z', .14); cyl(x, y, z + 1.17, r * .7, .1, sopra, 'z', .04)
def croce(x, y, z, s, m): box(x, y, z, s, s * .34, .4, m, .06); box(x, y, z, s * .34, s, .4, m, .06)
def quattro(x, y, z, p, r, m): [cyl(x + p * math.cos(math.radians(a)), y + p * math.sin(math.radians(a)), z, r, .4, c, 'z', .1) for a, c in zip((90, 0, 270, 180), m)]
def dorsali(x, y, z, m): [(slab(s * x, y, z + .5, 2.4, 1, .7, .4, m, .2), slab(s * x, y + .2, z - .7, 2.2, 1.4, 1.1, .5, m, .3)) for s in (-1, 1)]
PS4 = [(0, 2.9), (2, 2.9), (3.6, 3.2), (5.3, 2.9), (6.3, 1.5), (7, -1.2), (7.3, -3.8), (6.6, -5), (5.4, -4.6), (4.5, -2.8), (3.4, -1.8), (1.6, -1.7), (0, -1.7)]
PS5 = [(0, 3), (2.4, 3), (4.6, 3.1), (6.3, 2.3), (7.2, .4), (7.7, -2.4), (7.6, -4.6), (6.6, -5.3), (5.4, -4.6), (4.4, -2.9), (3.2, -2.1), (1.4, -2), (0, -2)]
XBOX = [(0, 3.1), (1.6, 3.1), (3.6, 3.3), (5.4, 2.7), (6.5, .9), (7.2, -1.8), (7.3, -4), (6.5, -5), (5.3, -4.5), (4.2, -2.9), (2.8, -2.1), (1.2, -2), (0, -2)]
def ps4():
    def f():
        sagoma(PS4, 0, 2.3, 'pece', .95); dorsali(4.5, 3, 1, 'gomma'); slab(0, 1.4, 2.2, 4.2, 2.6, .22, .4, 'antracite', .07); slab(0, 3, 1, 3, .4, .6, .2, 'ledblu', .1)
        [cyl(s * 4.7, .7, 2.32, 1.6, .16, 'nero', 'z', .05) for s in (-1, 1)]; [box(-4.7 + dx, .7 + dy, 2.36, .75 if dx else .6, .75 if dy else .6, .36, 'grafite', .1) for dx, dy in ((.72, 0), (-.72, 0), (0, .72), (0, -.72))]; quattro(4.7, .7, 2.5, .88, .4, ('verde', 'rosso', 'azzurro', 'corallo'))
        [levetta(s * 2.35, -1.35, 2.2) for s in (-1, 1)]; cyl(0, -1, 2.35, .32, .16, 'grigio', 'z', .04); [slab(s * 2.6, 1.9, 2.25, .3, .8, .14, .12, 'grigio', .04) for s in (-1, 1)]; [ball(-.5 + i * .25, -.35, 2.32, .06, 'gomma') for i in range(5)]
    posa(f, 52)
def ps5():
    def f():
        sagoma(PS5, 0, 2.2, 'neve', .95); sagoma([(0, 1), (1.9, 1), (2.7, .2), (3.6, -.7), (3.7, -1.9), (2.6, -2.6), (0, -2.4)], .35, 2, 'pece', .3); dorsali(4.9, 3, 1, 'grafite')
        slab(0, 1.7, 2.12, 4.7, 2.3, .26, .5, 'neve', .08); [tube([(s * 2.5, 2.7, 2.24), (s * 2.35, .7, 2.24)], .07, 'ledblu') for s in (-1, 1)]; [box(-5.1 + dx, .7 + dy, 2.16, .72 if dx else .56, .72 if dy else .56, .34, 'perla', .1) for dx, dy in ((.74, 0), (-.74, 0), (0, .74), (0, -.74))]; quattro(5.1, .7, 2.3, .92, .42, ('perla',) * 4)
        [levetta(s * 2.35, -1.3, 2.2) for s in (-1, 1)]; slab(0, -.75, 2.3, .9, .36, .14, .16, 'grigio', .04); [slab(s * 3.2, 2, 2.16, .28, .7, .14, .12, 'perla', .04) for s in (-1, 1)]
    posa(f, 52)
def xbox_one():
    def f():
        sagoma(XBOX, 0, 2.4, 'neve', 1); dorsali(4.2, 3, 1, 'gomma'); slab(0, 2.6, 1.9, 4.6, 1.3, .5, .5, 'gomma', .2); cyl(0, 2, 2.5, .56, .24, 'neve', 'z', .06)
        levetta(-4.3, 1, 2.3, .9); levetta(2.2, -1, 2.3, .9); quattro(4.4, 1, 2.5, .92, .44, ('oro', 'rosso', 'verde', 'blu')); [cyl(s * .95, .7, 2.42, .24, .14, 'grigio', 'z', .04) for s in (-1, 1)]; croce(-2.2, -1, 2.35, 1.9, 'pece')
    posa(f, 52)
ELITE = [(0, 3), (1.5, 3), (3, 3.15), (4.5, 3.1), (5.8, 2.3), (6.7, .7), (7.5, -1.6), (8, -4), (7.7, -5.5), (6.9, -5.9), (5.9, -5.2), (4.9, -3.8), (4, -2.75), (2.9, -2.35), (1.4, -2.3), (0, -2.3)]
def zigrino(nome='zigrino', scala=1.05, giri=(45, -45), storta=(.3, .25)):   # gomma con la trama a rombi (o a puntini)
    m = mat(nome); t = m.node_tree
    if t.nodes.get('trama'): return
    n, l = t.nodes, t.links; b = next(x for x in n if x.type == 'BSDF_PRINCIPLED'); c = n.new('ShaderNodeTexCoord'); q = n.new('ShaderNodeMath'); q.operation = 'MULTIPLY'; q.name = 'trama'; u = n.new('ShaderNodeBump'); u.inputs['Strength'].default_value = 1; u.inputs['Distance'].default_value = .09
    for i, a in enumerate(giri):
        r = n.new('ShaderNodeMapping'); r.inputs['Rotation'].default_value = (*storta, math.radians(a)); w = n.new('ShaderNodeTexWave'); w.inputs['Scale'].default_value = scala; l.new(c.outputs['Object'], r.inputs[0]); l.new(r.outputs[0], w.inputs['Vector']); l.new(w.outputs['Fac'], q.inputs[i])
    l.new(q.outputs[0], u.inputs['Height']); l.new(u.outputs[0], b.inputs['Normal']); b.inputs['Roughness'].default_value = .6
def impugna(o, a, b, m):                                   # colora di m tutto quello che sta oltre la linea a→b, dai due lati
    import bmesh
    d = bpy.context.evaluated_depsgraph_get(); me = bpy.data.meshes.new_from_object(o.evaluated_get(d)); o.modifiers.clear(); o.data = me; me.materials.append(mat(m)); bm = bmesh.new(); bm.from_mesh(me); n = Vector((a[1] - b[1], b[0] - a[0], 0)).normalized()
    for g in (1, -1): bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(g * a[0], a[1], 0), plane_no=(g * n.x, n.y, 0), dist=1e-4)
    for q in bm.faces:
        c = q.calc_center_median(); q.smooth = True
        if (abs(c.x) - a[0]) * n.x + (c.y - a[1]) * n.y > 0: q.material_index = 1
    bm.to_mesh(me); bm.free(); w = o.modifiers.new('w', 'WEIGHTED_NORMAL'); w.keep_sharp = True; w.weight = 100
def faccia(P, m): me = bpy.data.meshes.new('f'); me.from_pydata(P, [], [list(range(len(P)))]); o = bpy.data.objects.new('f', me); bpy.context.collection.objects.link(o); return finish(o, m, 0)
def lettera(x, y, z, t, k, m):
    c = bpy.data.curves.new('t', 'FONT'); c.body = t; c.size = k; c.align_x = c.align_y = 'CENTER'; c.extrude = .02; c.offset = .012; c.materials.append(mat(m)); o = bpy.data.objects.new('t', c); bpy.context.collection.objects.link(o); o.location = (x, y, z); return o
def disco_croce(x, y, z, R):                                # croce a disco: nove facce inclinate, dal nero all'argento
    cyl(x, y, z - .02, R + .1, .3, 'cromo', 'z', .08); s = R * .7; T = {(-1, 1): 'pece', (0, 1): 'neroluc', (1, 1): 'pece', (-1, 0): 'gomma', (0, 0): 'grafite', (1, 0): 'ardesia', (-1, -1): 'grigio', (0, -1): 'neve', (1, -1): 'argento'}
    alto = lambda px, py: z + .2 + .16 * max(0, (math.hypot(px, py) - s / 2) / R)
    for (i, k), m in T.items():
        x0, x1 = (-R, -s / 2) if i < 0 else (s / 2, R) if i else (-s / 2, s / 2); y0, y1 = (-R, -s / 2) if k < 0 else (s / 2, R) if k else (-s / 2, s / 2)
        P = [(a, b) for a in (x0, x1) for b in (y0, y1) if math.hypot(a, b) <= R] + [(R * math.cos(t * math.pi / 90), R * math.sin(t * math.pi / 90)) for t in range(180) if x0 <= R * math.cos(t * math.pi / 90) <= x1 and y0 <= R * math.sin(t * math.pi / 90) <= y1]
        P += [(a, g * math.sqrt(R * R - a * a)) for a in (x0, x1) for g in (-1, 1) if abs(a) < R and y0 <= g * math.sqrt(R * R - a * a) <= y1] + [(g * math.sqrt(R * R - b * b), b) for b in (y0, y1) for g in (-1, 1) if abs(b) < R and x0 <= g * math.sqrt(R * R - b * b) <= x1]
        P = sorted({(round(a, 4), round(b, 4)) for a, b in P}); cx, cy = sum(p[0] for p in P) / len(P), sum(p[1] for p in P) / len(P); P.sort(key=lambda p: math.atan2(p[1] - cy, p[0] - cx)); faccia([(x + a, y + b, alto(a, b)) for a, b in P], m)
    for t in range(16): a = t * math.pi / 8; g = t % 4 == 0; box(x + (R + .42) * math.cos(a), y + (R + .42) * math.sin(a), z - .085, .34 if g else .24, .07, .03, 'verde' if g else 'grigio', .005, (0, 0, a))
def xbox_elite():                                          # come la vera: fascia argento, disco sfaccettato, impugnature zigrinate, palette sotto
    def f():
        zigrino(); impugna(sagoma(ELITE, 0, 2.7, 'neroxb', 1.3), (6.75, 1.3), (3.85, -2.7), 'zigrino')
        for s in (-1, 1):
            sagoma([(s * x, y) for x, y in ((2.2, 3.1), (3.2, 3.5), (4.6, 3.5), (6, 2.7), (6.5, 1.9), (6.1, 1.8), (5.3, 2.5), (4.2, 2.75), (3, 2.6))], 1.3, 1.1, 'argento', .3, 1, True); slab(s * 4.5, 3.1, -.1, 2.2, 1.3, 1.3, .5, 'argento', .4)
            ball(s * 3.75, -3, .55, .42, 'argento', (.7, 2, .5))
            cyl(s * 1.25, .85, 2.7, .4, .12, 'neroluc', 'z', .04)
        sagoma([(0, 3.3), (1.8, 3.3), (2.45, 3.25), (2.4, 3), (1.7, 1.95), (1.35, 1.6), (.9, 1.55), (0, 1.55)], 1.4, 1.42, 'argento', .22)
        cyl(0, 2.45, 2.84, .72, .16, 'neroluc', 'z', .05); cyl(0, 2.45, 2.92, .56, .1, 'luce', 'z', .04)
        [box(1.25, .85 + d, 2.76, .4, .06, .02, 'argento', 0) for d in (-.13, 0, .13)]; box(1.12 - 2.45, .93, 2.76, .26, .2, .02, 'argento', 0); box(1.3 - 2.45, .77, 2.76, .26, .2, .03, 'grigio', 0)
        slab(0, .1, 2.66, .8, .36, .12, .17, 'neroluc', .03); [box(.35, -1 - i * .3, 2.68, .42, .14, .04, 'luce', .02) for i in range(3)]
        for x, y in ((-4.1, 1.1), (2.45, -.95)):
            cyl(x, y, 2.68, 1.28, .14, 'neroluc', 'z', .05); ring(x, y, 2.74, 1.24, .07, 'antracite'); cyl(x, y, 3.1, .5, 1, 'argento'); cyl(x, y, 3.65, .98, .36, 'zigrino', 'z', .1); cyl(x, y, 3.84, .74, .06, 'pece', 'z', .02); ring(x, y, 3.84, .78, .06, 'grigio')
        disco_croce(-1.95, -.85, 2.78, 1.3)
        for a, t in ((90, 'Y'), (0, 'B'), (270, 'A'), (180, 'X')): x, y = 4.45 + 1.02 * math.cos(math.radians(a)), 1.1 + 1.02 * math.sin(math.radians(a)); cyl(x, y, 2.78, .52, .4, 'neroluc', 'z', .14); lettera(x, y, 3, t, .85, 'argento')
    posa(f, 54)
def switch_pro():
    def f():
        sagoma(XBOX, 0, 2.2, 'grafite', .95); dorsali(4.2, 3, 1, 'gomma'); levetta(-4.3, 1, 2.1, .9); levetta(2.2, -1, 2.1, .9); quattro(4.4, 1, 2.3, .92, .44, ('nero',) * 4); croce(-2.2, -1, 2.15, 1.9, 'pece')
        [slab(s * 1.7, 1.8, 2.15, .7, .2, .14, .08, 'neve', .03) for s in (-1, 1)]; box(1.7, 1.8, 2.15, .2, .7, .14, 'neve', .03); cyl(1.1, .8, 2.25, .3, .14, 'grigio', 'z', .04); slab(-1.1, .8, 2.2, .5, .5, .14, .12, 'grigio', .04)
    posa(f, 52)
def arcade_stick():
    def f():
        slab(0, 0, 0, 15, 9, 1.9, .9, 'pece', .3); slab(0, 0, 1.86, 13.6, 7.6, .1, .6, 'cobalto', .02); cyl(-4.6, 0, 2, 1.1, .14, 'gomma'); cyl(-4.6, 0, 3, .2, 2.2, 'cromo'); ball(-4.6, 0, 4.4, 1, 'rosso')
        [cyl(-.6 + i * 1.75, y + dy, 2.1, .75, .4, m, 'z', .12) for y, m in ((.95, 'neve'), (-1, 'oro')) for i, dy in enumerate((-.3, .25, .3, .1))]; [cyl(3.4 + i * .9, 3, 2, .26, .2, 'grigio', 'z', .05) for i in range(3)]
    posa(f, 22)
def flight_stick():                                        # cloche e manetta
    slab(-3.2, 0, 0, 6.4, 7, 1.4, 1.4, 'pece', .3); cyl(-3.2, 0, 1.7, 1.7, .6, 'gomma', 'z', .2, 1.2); posa(lambda: (slab(0, 0, 0, 1.7, 2.1, 5.4, .8, 'antracite', .4), slab(0, -.2, 5, 2.3, 2.7, 2.2, .9, 'nero', .5), ball(.4, -1.5, 6.6, .3, 'rosso'), ball(-.5, -1.5, 6.2, .26, 'grigio'), slab_f(0, -1.3, 4.3, .7, 1.1, .4, .25, 'oro', .1)), 8, loc=(-3.2, 0, 1.9))
    slab(4.2, 0, 0, 5.6, 8, 2, 1.2, 'pece', .3); [box(3.3 + i * 1.8, 0, 2, .3, 5.6, .06, 'gomma', .01) for i in range(2)]; [(box(3.3 + i * 1.8, .6 - i * .3, 2, .4, .5, 2.6, 'acciaio', .06), slab(3.3 + i * 1.8, .4 - i * .3, 4.4, 1.5, 2.4, 1.2, .5, 'antracite', .35)) for i in range(2)]; [ball(2.4 + i * .9, -3.4, 2, .24, m) for i, m in enumerate(('rosso', 'verde', 'oro', 'ledblu'))]

# ---- microfoni
def griglia_mic(z, h, r, m='cromo', n=6): cyl(0, 0, z + h / 2, r, h, m, 'z', .1); ball(0, 0, z + h, r, m, (1, 1, .85)); [ring(0, 0, z + (i + .5) * h / n, r + .01, .05, 'grigio') for i in range(n)]
def blue_yeti():
    cyl(0, 0, .4, 3.7, .8, 'perla', 'z', .25); cyl(0, 0, .85, 3.1, .2, 'gomma', 'z', .05); [(tube([(s * 2.5, 0, .7), (s * 2.7, 0, 3), (s * 2.7, 0, 6)], .36, 'perla', True), cyl(s * 2.55, 0, 6, .75, .6, 'grigio', 'x', .15)) for s in (-1, 1)]
    cyl(0, 0, 5.3, 2, 6.2, 'perla', 'z', .3); griglia_mic(8.4, 2.4, 2, 'acciaio', 7); ring(0, 0, 8.35, 2.02, .12, 'cromo'); cyl(0, -2, 5.6, .55, .5, 'grigio', 'y', .12); slab_f(0, -2.02, 7.2, .8, .5, .2, .2, 'antracite', .05); ball(0, -2.05, 4.2, .2, 'rossoled', (1, .5, 1))
def snowball():
    [tube([(0, 0, 3.4), (math.cos(a) * 1.2, math.sin(a) * 1.2, 2.6), (math.cos(a) * 3, math.sin(a) * 3, .3)], .22, 'cromo', True) for a in (-1.57, .52, 2.62)]; cyl(0, 0, 3.7, .5, .9, 'cromo'); ball(0, 0, 7.3, 3.4, 'neve'); cyl(0, -2.75, 7.3, 2.1, .9, 'grigio', 'y', .3); ball(0, -2.85, 7.3, 1.9, 'acciaio', (1, .45, 1)); [ring(0, -3.32 + i * .1, 7.3, .5 + i * .42, .05, 'grigio', (math.pi / 2, 0, 0)) for i in range(4)]; ring(0, 0, 7.3, 3.42, .07, 'perla'); ball(0, -2.4, 9.7, .16, 'rossoled')
def shure_mv7():                                           # MV7: cilindro nero sulla forcella
    slab(0, 0, 0, 5.4, 5.4, .7, 2.4, 'pece', .15); cyl(0, 0, 1.6, .32, 2.2, 'acciaio'); [tube([(0, 0, 2.6), (s * 2.6, 0, 2.8), (s * 2.7, 0, 5)], .3, 'pece', True) for s in (-1, 1)]
    def f(): cyl(0, 1.8, 0, 1.9, 5, 'pece', 'y', .5); cyl(0, -2.4, 0, 2.15, 4.2, 'gomma', 'y', 1.4); cyl(0, -.4, 0, 2.05, .4, 'antracite', 'y', .1); slab(0, 1.9, 1.75, .8, 3.4, .22, .3, 'antracite', .06); tube([(0, .6, 1.98), (0, 3, 1.98)], .08, 'verde'); [cyl(s * 2.2, .9, 0, .8, .7, 'antracite', 'x', .15) for s in (-1, 1)]; cyl(0, 4.3, 0, 1.2, .3, 'grigio', 'y', .06)
    posa(f, 10, loc=(0, -.4, 5.3)); cavo(0, 3.6, 5)
def shure_mv5():                                           # MV5 / MV51: tondo sul piedino
    slab(0, .6, 0, 5, 4, .5, 1.6, 'acciaio', .1); posa(lambda: slab(0, 0, 0, 2, .5, 3.6, .2, 'acciaio', .1), -8, loc=(0, 1.2, .3)); ball(0, 0, 6, 3, 'grigio'); cyl(0, -1.1, 6, 2.95, .5, 'cromo', 'y', .15); ball(0, -1.2, 6, 2.6, 'pece', (1, .75, 1)); [ring(0, -3.02 + i * .22, 6, .6 + i * .45, .05, 'antracite', (math.pi / 2, 0, 0)) for i in range(3)]; [ball(-.7 + i * .7, 1.2, 8.7, .2, m) for i, m in enumerate(('verde', 'oro', 'grigio'))]; ball(2.4, -1, 7.9, .2, 'verde')
def rode_nt():
    [tube([(0, 0, 1.6), (math.cos(a) * 3, math.sin(a) * 3, .3)], .3, 'pece', True) for a in (-1.57, .52, 2.62)]; cyl(0, 0, 2.4, .4, 2, 'acciaio'); slab(0, 0, 3.4, 3.4, 3, 4.6, 1.3, 'antracite', .3); slab(0, 0, 7.9, 4, 3.4, 4.4, 1.5, 'pece', .8); slab(0, 0, 7.75, 3.8, 3.2, .24, 1.4, 'cromo', .05); cyl(0, -1.55, 5.9, .55, .4, 'grigio', 'y', .1); ball(0, -1.52, 4.4, .24, 'oro', (1, .5, 1))
    ring(0, -3.6, 9.6, 2.4, .16, 'pece', (math.pi / 2, 0, 0)); cyl(0, -3.6, 9.6, 2.3, .06, 'fume', 'y', .01); tube([(0, -3.6, 7.2), (0, -3, 5), (0, -1, 3.2)], .16, 'pece', True)
def quadcast():                                            # QuadCast: sospeso, con la luce rossa
    cyl(0, 0, .3, 3.3, .6, 'pece', 'z', .2); cyl(0, 1.6, 3.2, .3, 5.4, 'pece'); ring(0, 0, 4, 2.5, .22, 'pece'); ring(0, 0, 7.4, 2.5, .22, 'pece'); [tube([(2.5 * math.cos(a), 2.5 * math.sin(a), 4), (2.5 * math.cos(a), 2.5 * math.sin(a), 7.4)], .12, 'gomma') for a in (.78, 2.36, 3.93, 5.5)]
    cyl(0, 0, 4, 1.7, 3, 'nero', 'z', .3); cyl(0, 0, 7.4, 1.66, 4, 'rossoled', 'z', .2); [ring(0, 0, 5.6 + i * .52, 1.72, .1, 'pece') for i in range(8)]; [box(1.68 * math.cos(a), 1.68 * math.sin(a), 5.5, .1, .1, 4, 'pece', .02, (0, 0, a)) for a in [k * math.pi / 6 for k in range(12)]]; slab(0, 0, 9.4, 3.2, 3.2, .6, 1.55, 'pece', .2); cyl(0, 0, 2.3, 1.2, .5, 'grigio', 'z', .1)
def elgato_wave():
    cyl(0, 0, .3, 2.9, .6, 'pece', 'z', .15); cyl(0, 1.6, 2.6, .3, 4.2, 'acciaio'); [tube([(0, 1.6, 4.4), (s * 2.3, 1.2, 4.6), (s * 2.35, 0, 5.4)], .24, 'pece', True) for s in (-1, 1)]; slab_f(0, 0, 6.4, 4.2, 6.6, 2.4, .5, 'pece', .25); slab_f(0, -1.22, 8, 3.6, 2.8, .16, .3, 'antracite', .04); [slab_f(0, -1.32, 6.95 + i * .42, 3.2, .16, .06, .06, 'gomma', .01) for i in range(6)]; cyl(0, -1.4, 5, .8, .5, 'grafite', 'y', .15); tube([(-.7, -1.26, 3.7), (.7, -1.26, 3.7)], .08, 'ledblu'); cavo(0, 1.2, 4)
def at2020():                                              # condensatore da studio (AT2020USB, Fifine)
    [tube([(0, 0, 1.6), (math.cos(a) * 3, math.sin(a) * 3, .3)], .26, 'antracite', True) for a in (-1.57, .52, 2.62)]; cyl(0, 0, 2.4, .36, 2, 'acciaio'); cyl(0, 0, 5.4, 1.75, 4.6, 'pece', 'z', .35); ring(0, 0, 7.8, 1.72, .14, 'cromo'); cyl(0, 0, 9, 1.72, 2.4, 'antracite', 'z', .3); ball(0, 0, 10.1, 1.72, 'antracite', (1, 1, .7)); [ring(0, 0, 8.1 + i * .4, 1.74, .05, 'grigio') for i in range(6)]; ball(0, -1.75, 6.6, .22, 'ledblu', (1, .5, 1)); cyl(0, -1.75, 5, .4, .3, 'grigio', 'y', .08)

# ---- webcam
def morsetto(z=2.6, m='pece'): slab(0, .2, z, 4, 2.6, .5, .5, m, .12); posa(lambda: slab(0, 0, 0, 3.4, .5, 2.6, .2, m, .1), 14, loc=(0, 1.5, .2)); slab(0, -1.2, z - .7, 3.4, .5, 1, .2, m, .1)
def logi_c920(): morsetto(); cyl(0, .1, 3.6, .7, 1, 'antracite'); slab_f(0, 0, 5.4, 12.4, 3.2, 2.6, 1.55, 'pece', .4); slab_f(0, -1.3, 5.4, 11.4, 2.5, .16, 1.2, 'vetro', .03); obiettivo(0, -1.45, 5.4, 1.15); [slab_f(s * 4, -1.42, 5.4, 1.9, .5, .06, .2, 'gomma', .01) for s in (-1, 1)]; [ball(s * 1.75, -1.42, 5.4, .13, 'ledblu', (1, .5, 1)) for s in (-1, 1)]; cavo(3.5, 1.2, 5)
def logi_brio(): morsetto(); slab_f(0, 0, 4.7, 11.6, 3.2, 2, 1.5, 'antracite', .35); slab_f(0, -1, 4.7, 11, 2.7, .14, 1.3, 'gomma', .03); obiettivo(0, -1.12, 4.7, 1.1, 'grigio'); cyl(-3.4, -1.1, 4.7, .5, .12, 'fume', 'y', .03); cyl(3.4, -1.1, 4.7, .5, .12, 'fume', 'y', .03); ball(1.9, -1.1, 4.7, .13, 'luce', (1, .5, 1)); cavo(0, 1, 4.6)
def streamcam(): morsetto(2.2, 'neve'); cyl(0, .2, 3, .5, 1, 'perla'); slab_f(0, 0, 6, 6.4, 5.4, 3, 1.6, 'neve', .5); slab_f(0, -1.5, 6, 5.4, 4.5, .16, 1.2, 'perla', .04); obiettivo(0, -1.65, 6, 1.7, 'pece'); ball(1.95, -1.62, 7.6, .16, 'luce', (1, .5, 1)); cavo(0, 1.4, 6, 'perla')
def razer_kiyo(): slab(0, .4, 0, 4.6, 4, .6, 1.4, 'pece', .12); posa(lambda: slab(0, 0, 0, 2, .7, 4, .3, 'pece', .15), -6, loc=(0, .8, .4)); cyl(0, 0, 7, 3.7, 1.5, 'pece', 'y', .4); ring(0, -.72, 7, 2.6, .4, 'luce', (math.pi / 2, 0, 0)); cyl(0, -.7, 7, 1.9, .5, 'gomma', 'y', .12); obiettivo(0, -1, 7, 1.2, 'antracite'); cavo(0, .7, 6)
def elgato_facecam(): morsetto(2.2); cyl(0, .2, 3, .5, 1, 'acciaio'); slab_f(0, 0, 5.4, 8.6, 4.4, 3, .6, 'pece', .25); [box(-3.6 + i * .5, 0, 7.55, .24, 2.4, .12, 'antracite', .02) for i in range(15)]; slab_f(0, -1.5, 5.4, 7.6, 3.5, .14, .4, 'antracite', .03); obiettivo(0, -1.65, 5.4, 1.5, 'cromo'); ball(3, -1.6, 6.5, .16, 'rossoled', (1, .5, 1)); cavo(0, 1.4, 5)
def ptz_cam():                                             # OBSBOT, Insta360 Link: testa su snodo
    slab(0, .3, 0, 4.6, 4.6, 1.5, 1.6, 'pece', .4); tube([(-.9, -2.02, .75), (.9, -2.02, .75)], .1, 'verdino'); cyl(0, .3, 1.9, 1.2, .8, 'antracite'); tube([(0, .3, 2.2), (1.6, .3, 2.7), (2.5, .3, 4.2), (2.5, .3, 5.6)], .5, 'pece', True); cyl(2.1, .3, 5.6, 1, .8, 'antracite', 'x', .2); posa(lambda: (slab_f(0, 0, 0, 3.8, 3.6, 3.2, 1, 'pece', .5), obiettivo(0, -1.7, 0, 1.25, 'grigio')), -6, loc=(-.2, .1, 5.7))
def meeting_bar():                                         # barre per riunioni (MeetUp, Rally)
    slab_f(0, 0, 3, 15.6, 3.4, 3, 1.2, 'pece', .4); [slab_f(s * 4.9, -1.5, 3, 5, 2.6, .16, .9, 'antracite', .04) for s in (-1, 1)]; [box(s * 4.9 - 1.9 + i * .42, -1.62, 2.1, .18, .06, 1.8, 'gomma', .01) for s in (-1, 1) for i in range(10)]; cyl(0, -1.5, 3, 1.7, .5, 'grafite', 'y', .15); obiettivo(0, -1.8, 3, 1.35); slab(0, .2, .1, 7, 3, 1, .8, 'antracite', .2); ball(1.95, -1.6, 3.9, .14, 'ledblu', (1, .5, 1))

# ---- audio e musica
def headset():                                             # cuffie con microfono
    tube([(-3.7, 0, 5)] + [(3.9 * math.cos(math.radians(a)), 0, 6 + 4.4 * math.sin(math.radians(a))) for a in range(170, 9, -16)] + [(3.7, 0, 5)], .5, 'pece', True); tube([(2.9 * math.cos(math.radians(a)), 0, 6.6 + 3.3 * math.sin(math.radians(a))) for a in range(140, 39, -12)], .5, 'grafite', True)
    [(cyl(s * 3.7, 0, 4, 2.2, 1.5, 'pece', 'x', .5), cyl(s * 2.8, 0, 4, 2, .9, 'grafite', 'x', .4), cyl(s * 4.5, 0, 4, 1.3, .16, 'ledblu', 'x', .04)) for s in (-1, 1)]; tube([(-3.9, -1.4, 3.2), (-3.9, -3.4, 2), (-2.6, -4.6, 1.7), (-1.4, -4.8, 1.9)], .16, 'antracite', True); ball(-1, -4.8, 2, .5, 'gomma', (1.3, 1, 1)); tube([(3.7, .4, 1.9), (3.7, .8, .6), (4.6, 1.6, .2), (6, 1, .2)], .16, 'antracite', True)
def speakerphone():                                        # vivavoce tondo (Jabra Speak)
    cyl(0, 0, .9, 5.4, 1.5, 'pece', 'z', .6); cyl(0, 0, 1.75, 4, .3, 'antracite', 'z', .1); [ring(0, 0, 1.9, r * .55 + .6, .07, 'gomma') for r in range(6)]; ring(0, 0, 1.68, 4.6, .13, 'verde'); [ball(4.65 * math.cos(math.radians(a)), 4.65 * math.sin(math.radians(a)), 1.72, .32, m, (1, 1, .3)) for a, m in ((-110, 'verde'), (-90, 'neve'), (-70, 'rosso'), (-50, 'neve'), (-130, 'neve'))]; tube([(5.2, 0, .8), (6.8, .2, .3), (7.4, 1.8, .2), (6.6, 3.4, .2)], .18, 'antracite', True)
def dac():                                                 # DAC e amplificatore per cuffie
    box(0, 0, .3, 9, 8.4, 2.9, 'pece', .14); slab_f(0, -4.24, 1.75, 8.6, 2.4, .1, .14, 'antracite', .03); cyl(2.4, -4.7, 1.75, 1, .9, 'cromo', 'y', .16); box(2.4, -5.18, 2.2, .14, .08, .5, 'rosso', .02); [(cyl(x, -4.36, 1.75, r, .2, 'acciaio', 'y', .05), cyl(x, -4.5, 1.75, r * .55, .08, 'gomma', 'y', .02)) for x, r in ((-3, .62), (-1.2, .42))]; led(.2, -4.34, 1.75, 2, .5, .13); piedi(3.6, 3.4)
def usb_mixer():                                           # mixer USB, GoXLR, Rodecaster
    def f():
        slab(0, 0, 0, 13, 9, 1.6, .7, 'pece', .25); [(box(-5 + i * 1.7, -2.2, 1.6, .22, 3.6, .06, 'gomma', .01), slab(-5 + i * 1.7, -2.6 + (i * 7 % 5) * .5, 1.65, 1, .6, .6, .15, 'neve', .12), slab(-5 + i * 1.7, .5, 1.6, 1, .7, .22, .2, m, .06), cyl(-5 + i * 1.7, 2, 1.95, .46, .7, 'grigio', 'z', .1), cyl(-5 + i * 1.7, 3.4, 1.9, .4, .6, m, 'z', .1)) for i, m in enumerate(('rosso', 'arancio', 'verde', 'ledblu', 'viola'))]
        slab(4.7, 2.4, 1.6, 2.6, 3, .1, .2, 'schermo', .02); [slab(4.1 + (i % 2) * 1.3, -.2 - (i // 2) * 1.2, 1.6, 1, .9, .24, .2, m, .08) for i, m in enumerate(('viola', 'azzurro', 'verdino', 'oro', 'corallo', 'neve'))]
    posa(f, 18)
def midi_keys():                                           # tastiera MIDI
    slab(0, 0, 0, 16, 7.2, 1.3, .5, 'pece', .18); [box(-7.1 + i * 1.02, -1.4, 1, .96, 4, .7, 'neve', .08) for i in range(15)]; [box(-6.6 + i * 1.02, -.5, 1.6, .56, 2.4, .5, 'gomma', .08) for i in range(14) if i % 7 not in (2, 6)]; [slab(-2 + (i % 4) * 1.15, 1.5 + (i // 4) * 1.05, 1.3, .95, .85, .2, .16, m, .06) for i, m in enumerate(('rossoled', 'oro', 'verdino', 'ledblu', 'viola', 'corallo', 'azzurro', 'neve'))]; [cyl(3.4 + (i % 4) * 1.1, 1.6 + (i // 4) * 1.1, 1.6, .36, .6, 'grigio', 'z', .1) for i in range(8)]; [slab(-6.6 + i * .9, 2, 1.3, .5, 1.8, .24, .2, 'antracite', .08) for i in range(2)]
def usb_speakers():                                        # casse da scrivania
    for s in (-1, 1): slab(s * 3.6, 0, .2, 4.4, 5, 8.4, .6, 'pece', .3); slab_f(s * 3.6, -2.5, 4.4, 4, 7.8, .12, .4, 'antracite', .03); cyl(s * 3.6, -2.62, 3, 1.6, .3, 'grigio', 'y', .1); ball(s * 3.6, -2.55, 3, 1.3, 'gomma', (1, .35, 1)); ball(s * 3.6, -2.95, 3, .5, 'grafite', (1, .4, 1)); cyl(s * 3.6, -2.62, 6.3, .8, .24, 'grigio', 'y', .08); ball(s * 3.6, -2.7, 6.3, .5, 'cromo', (1, .5, 1))
    cyl(3.6, -2.75, 7.7, .3, .3, 'ledblu', 'y', .06); tube([(-1.6, 1.8, .4), (0, 2.4, .2), (1.6, 1.8, .4)], .14, 'gomma', True)

# ---- collegamenti e memorie
def usb_hub():
    slab(0, 0, .1, 13, 4, 1.4, .7, 'acciaio', .2); [(box(-4.4 + i * 2.6, -2, .45, 1.9, .12, .75, 'gomma', .03), box(-4.4 + i * 2.6, -2.05, .8, 1.6, .1, .2, 'blu', .02)) for i in range(4)]; led(-4.4, 0, 1.5, 4, 2.6, .12, ('ledblu',)); tube([(-6.4, 0, .8), (-8, .2, .8), (-8.8, 2, .3), (-7.4, 3.6, .2), (-4.4, 3.8, .2)], .24, 'antracite', True)
def dock():                                                # docking station
    slab(0, 0, .1, 13.6, 5.6, 3.2, 1, 'grafite', .25); slab(0, 0, 3.3, 12.6, 4.6, .1, .8, 'perla', .03); [(box(-4.9 + i * 1.7, -2.8, 1.4, 1.15, .1, .5, 'gomma', .03), box(-4.9 + i * 1.7, -2.84, 1.62, .95, .08, .14, 'blu', .01)) for i in range(3)]; [slab_f(.5 + i * 1.3, -2.82, 1.65, .85, .36, .08, .16, 'gomma', .02) for i in range(2)]; cyl(3.4, -2.82, 1.65, .32, .1, 'gomma', 'y', .02); slab_f(5, -2.82, 1.65, 1.5, .3, .08, .1, 'gomma', .02); ball(6.1, -2.84, 1.65, .15, 'ledblu', (1, .5, 1)); tube([(-5.4, 2.8, 1.4), (-5.4, 4.4, 1.2), (-6.8, 5, .3), (-8.4, 3.8, .24)], .24, 'antracite', True)
# ---- dischi portatili: appoggiati inclinati, presa in basso
def presa(z, w=1.1, y=-5): box(0, y, z, w, .2, .42, 'gomma', .05)
def corda(x0, y0, x1, y1, z, m, t=.3): tube([(x0, y0, z), (x0, y0 + .5, z), ((x0 + x1) / 2 + .7, max(y0, y1) + 1.5, z), (x1, y1 + .5, z), (x1, y1, z)], t, m, True)
def disco(f, a=24): posa(f, a)
def samsung_t7(): disco(lambda: (slab(0, 0, 0, 6.6, 10, 1.1, 1.1, 'cobalto', .3), slab(0, 0, 1.06, 5.8, 9.2, .06, .9, 'blu', .02), slab(0, -3.4, 1.1, 1.8, .36, .06, .16, 'neve', .02), ball(2.2, -4.2, 1.14, .16, 'verde', (1, 1, .4)), presa(.35, 1.1, -4.95)))
def samsung_shield(): disco(lambda: (slab(0, 0, 0, 7.4, 11, 1.7, 1.2, 'petrolio', .4), slab(0, .5, 1.62, 5.8, 8.2, .14, .7, 'petrolio', .04), [box(0, -2.8 + i * .75, 1.74, 5, .34, .14, 'petrolio', .05) for i in range(9)], slab(0, -4.4, 1.68, 2, .4, .06, .18, 'neve', .02), ball(2.5, -4.6, 1.72, .17, 'verde', (1, 1, .4)), presa(.6, 1.3, -5.45)))
def samsung_t9(): disco(lambda: (slab(0, 0, 0, 7.4, 11, 1.8, 1.4, 'pece', .4), [box(-.2, -3.2 + i * 1.02, 1.76, 6.4, .52, .16, 'antracite', .06, (0, 0, .42)) for i in range(7)], slab(0, -4.6, 1.76, 1.9, .4, .06, .18, 'neve', .02), ball(2.6, 4.5, 1.8, .17, 'verde', (1, 1, .4)), presa(.65, 1.3, -5.45)))
def angoli(P, r):                                          # poligono con gli angoli arrotondati
    F = []
    for i in range(len(P)):
        a, b, c = (Vector(P[(i + k) % len(P)]) for k in (-1, 0, 1)); u, v = b + (a - b).normalized() * r, b + (c - b).normalized() * r; F += [tuple(u * (1 - t) ** 2 + 2 * t * (1 - t) * (b * .8 + (u + v) * .1) + v * t * t) for t in (q / 12 for q in range(13))]
    return F
def sandisk(corpo, faccia_m, bordo, cornice=None):         # col foro passante a goccia nell'angolo
    zigrino('puntini', 1.25, (0, 90), (0, 0)); B = [(-3.1, 5.8), (3.1, 5.8), (3.1, -5.8), (-3.1, -5.8)]; G = [(.45, 5.35), (2.72, 5.35), (2.72, 1.75), (.75, 3.05)]
    def solido(P, r, z, h, m, e): return sagoma(angoli(P, r), z, h, m, e, 1, True, False)
    def fora(o, P, r):
        t = solido(P, r, -.05, 1.6, 'neroluc', 0); t.modifiers.clear(); t.hide_render = True; b = o.modifiers.new('foro', 'BOOLEAN'); b.object = t; b.operation = 'DIFFERENCE'; b.solver = 'EXACT'
    fora(solido(B, 1.3, 0, 1.3, corpo, .34), G, .7)
    if cornice: fora(solido([(x * .93, y * .96) for x, y in B], 1.15, .2, 1.18, cornice, .2), G, .7)
    fora(solido(G, .7, -.02, 1.46, bordo, .14), [(.98, 5), (2.4, 5), (2.4, 2.25), (1.16, 3.2)], .5)
    solido([(-2.72, 5.35), (.05, 5.35), (.35, 2.85), (2.72, 1.3), (2.72, -5.35), (-2.72, -5.35)], .95, 1.2, .2, faccia_m, .06); slab(0, .2, 1.39, 1.9, .34, .04, .12, 'neve', .01); presa(.45, 1.1, -5.75)
def sandisk_extreme(): disco(lambda: sandisk('neroxb', 'puntini', 'rossoar'), 26)
def sandisk_pro(): disco(lambda: sandisk('arancio', 'puntini', 'arancio', 'neroxb'), 26)
def crucial_x9(): disco(lambda: (slab(0, 0, 0, 7.4, 9.4, 1.3, 1.3, 'ardesia', .4), slab(0, 3.4, 1.24, 6.2, 1.6, .1, .7, 'neve', .03), slab(-1.6, 3.4, 1.34, 2.4, .36, .05, .16, 'blu', .02), cyl(2.6, -3.6, 1.3, .55, .1, 'gomma', 'z', .03), presa(.45, 1.2, -4.65)))
def crucial_x6(): disco(lambda: (slab(0, 0, 0, 9, 9, 1.3, 2.2, 'pece', .4), slab(0, 0, 1.24, 7.4, 7.4, .08, 1.7, 'gomma', .02), slab(0, 2.6, 1.32, 2.8, .4, .05, .18, 'perla', .02), presa(.45, 1.2, -4.45)))
def wd_passport_ssd(): disco(lambda: (slab(0, 0, 0, 6.6, 11.6, 1.1, 1.3, 'grigio', .4), [tube([(-2.8 + k * .02, -3.8 + i * .62, 1.06), (-1.2, -3.4 + i * .62, 1.12), (.6, -4 + i * .62, 1.12), (2.8, -3.6 + i * .62, 1.06)], .11, 'perla', True) for i in range(12) for k in (0,)], slab(1.5, 4.7, 1.06, 1.7, .5, .06, .2, 'neve', .02), presa(.35, 1.1, -5.75)))
def kingston_xs(): disco(lambda: (slab(0, 0, 0, 5.6, 11, 1.9, 2.4, 'pece', .55), slab(0, 0, 1.84, 4, 9, .1, 1.7, 'antracite', .03), slab(0, 2.8, 1.94, 2, .36, .05, .16, 'rosso', .02), ball(0, -4, 1.94, .2, 'ledblu', (1, 1, .4)), presa(.75, 1.2, -5.45)))
def lexar_sl(): disco(lambda: (slab(0, 0, 0, 6, 10.4, .9, .7, 'acciaio', .22), slab(0, 0, .86, 5.3, 9.6, .05, .5, 'cromo', .01), slab(0, 3.6, .9, 2, .36, .05, .1, 'grafite', .01), presa(.28, 1.1, -5.15)))
def lacie_rugged(): disco(lambda: (slab(0, 0, 0, 8.6, 12.6, 2.6, 1.5, 'arancio', .7), slab(0, 0, 2.5, 6.4, 10.2, .16, .6, 'acciaio', .04), slab(0, 3.6, 2.66, 2.2, .5, .05, .1, 'grigio', .01), [box(s * 4.32, -3 + i * 2, .8, .2, 1, 1, 'corallo', .06) for s in (-1, 1) for i in range(4)], ball(2.6, -4.6, 2.7, .18, 'ledblu', (1, 1, .4)), presa(.9, 1.8, -6.28)))
def lacie_ssd(): disco(lambda: (slab(0, 0, 0, 6.4, 9.4, 1.9, 1.4, 'arancio', .6), slab(0, 0, 1.84, 4.8, 7.4, .12, .6, 'corallo', .03), slab(0, 2.6, 1.96, 1.8, .4, .05, .1, 'neve', .01), presa(.7, 1.2, -4.65)))
def seagate_ssd(): disco(lambda: (slab(0, 0, 0, 6.4, 9.4, 1.3, 1, 'grafite', .35), slab(0, -.9, 1.24, 5.8, 7, .07, .5, 'perla', .02), [box(-2.6 + i * .52, -.9, 1.3, .1, 6.6, .03, 'grigio', .005) for i in range(11)], slab(0, 3.6, 1.28, 1.5, .4, .06, .16, 'verdino', .02), presa(.45, 1.1, -4.65)))
def nvme_box(): disco(lambda: (slab(0, 0, 0, 4.6, 12, 1.7, .5, 'grafite', .16), [box(-1.75 + i * .5, 0, 1.62, .24, 11, .36, 'ardesia', .05) for i in range(8)], slab(0, -5.2, 1.66, 3.6, .9, .4, .2, 'pece', .06), ball(1.2, -5.3, 2.1, .17, 'ledblu', (1, 1, .4)), presa(.6, 1.3, -5.95)))
def wd_elements(): disco(lambda: (slab(0, 0, 0, 9, 12, 2.1, 1, 'pece', .3), slab(0, 0, 2.02, 8.2, 11.2, .06, .8, 'gomma', .015), slab(-2.4, 4.2, 2.08, 2, .5, .05, .2, 'grigio', .01), slab(0, 0, .95, 9.06, 12.06, .12, 1, 'antracite', .03), ball(3.2, -5.98, 1.4, .16, 'neve', (1, .5, 1)), presa(.75, 1.9, -5.98)))
def wd_passport(): disco(lambda: (slab(0, 0, 0, 8.6, 12, 1.8, .8, 'blu', .22), slab(0, 2.8, 1.74, 8.2, 5.8, .06, .6, 'azzurro', .015), [box(-3 + i * .75, -2.6, 1.76, .28, 4.6, .1, 'cobalto', .03, (0, 0, -.2)) for i in range(9)], slab(-2.4, 4.4, 1.8, 2, .5, .05, .2, 'neve', .01), ball(3, -5.98, 1.1, .16, 'neve', (1, .5, 1)), presa(.65, 1.9, -5.98)))
def seagate_expansion(): disco(lambda: (slab(0, 0, 0, 8.8, 12.6, 1.7, .5, 'nero', .16), [box(-3 + i * 2, 4.6 - r * 2.05, 1.62 + .02 * ((i + r) % 2), 1.96, 2, .14 + .1 * ((i * 2 + r) % 3), ('pece', 'nero', 'gomma')[(i + r) % 3], .04, (.03 * ((i + r) % 3 - 1), .04 * ((i + 2 * r) % 3 - 1), 0)) for i in range(4) for r in range(5)], slab(0, -5.2, 1.66, 2, .5, .08, .2, 'verdino', .02), presa(.6, 1.9, -6.28)))
def seagate_onetouch(): disco(lambda: (slab(0, 0, 0, 8.6, 12.4, 1.6, 1.1, 'pece', .24), slab(0, 0, 1.5, 8.2, 12, .16, .95, 'acciaio', .05), slab(0, 4.6, 1.66, 2.2, .5, .05, .2, 'grafite', .01), [box(-3.6 + i * .3, 0, 1.655, .04, 11, .012, 'cromo', 0) for i in range(25)], ball(-3, -5.6, 1.66, .16, 'neve', (1, 1, .4)), presa(.55, 1.9, -6.18)))
def toshiba_canvio(): disco(lambda: (slab(0, 0, 0, 8.8, 12, 1.9, 1.7, 'grafite', .5), slab(0, 0, 1.86, 7, 10.2, .05, 1.2, 'ardesia', .01), slab(0, 3.6, 1.9, 3, .5, .05, .2, 'perla', .01), ball(0, -5.2, 1.88, .2, 'ledblu', (1, 1, .4)), presa(.7, 1.9, -5.98)))
def transcend_storejet(): disco(lambda: (slab(0, 0, 0, 9, 13, 2.5, 1.4, 'verdino', .6), slab(0, 0, 2.3, 7.4, 11.4, .34, 1, 'grafite', .1), slab(0, -4.4, 2.62, 2, .9, .16, .4, 'verdino', .05), [box(s * 4.52, -4 + i * 1.6, .6, .2, .8, 1.3, 'menta', .06) for s in (-1, 1) for i in range(6)], slab(0, 3.8, 2.64, 3, .5, .05, .2, 'perla', .01), presa(.9, 1.9, -6.48)))
def adata_rugged(): disco(lambda: (slab(0, 0, 0, 9, 12.6, 2.3, 1.6, 'cobalto', .5), slab(0, 0, 2.2, 7, 10.4, .2, 1, 'blu', .06), [tube([(s * 4.6, -4.8, 1.2), (s * 4.75, 0, 1.2), (s * 4.6, 4.8, 1.2)], .3, 'gomma', True) for s in (-1, 1)], tube([(-4.6, 4.8, 1.2), (-4, 6.4, 1.2), (4, 6.4, 1.2), (4.6, 4.8, 1.2)], .3, 'gomma', True), slab(0, 3.4, 2.38, 2.6, .5, .05, .2, 'neve', .01), presa(.8, 1.9, -6.28)))
def wd_game(): disco(lambda: (slab(0, 0, 0, 8.8, 12.4, 2.2, .3, 'pece', .12), [box(-3.6 + i * .8, -.2, 2.12, .4, 9, .18, 'antracite', .04) for i in range(10)], box(0, 5.3, 2.1, 7.8, 1, .16, 'antracite', .04), slab(-1.8, -5.4, 2.14, 3, .6, .12, .1, 'neve', .02), [cyl(sx * 3.9, sy * 5.7, 2.2, .22, .16, 'grigio', 'z', .03) for sx in (-1, 1) for sy in (-1, 1)], presa(.75, 1.9, -6.18)))
def wd_mybook():                                           # da scrivania, in piedi
    slab(0, 0, .2, 5, 13.4, 9.2, .5, 'pece', .16); [box(-1.75 + i * .5, -6.72, .7, .26, .12, 4.3, 'antracite', .03) for i in range(8)]; slab_f(0, -6.82, 8.3, 1.8, .5, .06, .2, 'neve', .01); ball(0, -6.8, 5.9, .16, 'ledblu', (1, .5, 1)); [box(sx * 2.52, 4.6 - i * .6, 5.6, .06, .3, 3, 'antracite', .02) for sx in (-1, 1) for i in range(7)]; [box(0, y, .05, 4, 1, .2, 'gomma', .05) for y in (-4.5, 4.5)]
def seagate_desktop():                                     # Expansion / One Touch Hub da scrivania
    slab(0, 0, .2, 5.4, 12, 11, .9, 'antracite', .25); slab_f(0, -6.02, 5.7, 4.6, 10, .1, .5, 'pece', .03); [box(-1.1 + (i % 2) * 2.2, -6.08, 1.1 + (i // 2) * 2, 2, .1 + .06 * (i % 3), 1.8, ('ardesia', 'gomma', 'grafite')[i % 3], .04) for i in range(8)]; slab_f(0, -6.1, 10, 1.6, .4, .06, .16, 'verdino', .01); ball(1.6, -6.08, 10, .15, 'neve', (1, .5, 1)); fessure(2.72, 1.4, 8, .5, 7, 2.6, 'grafite')
def hdd_dock():                                            # base per dischi nudi
    slab(0, 0, .2, 12, 8, 3.4, 1.2, 'pece', .35); slab(0, .4, 3.5, 11, 6.4, .14, .8, 'antracite', .04); [(box(0, y, 3.3, 8, w, h, 'acciaio', .08), box(-.3, y - w / 2 - .02, 5.2, 6.6, .05, h - 2.6, 'neve', .01), box(-1, y - w / 2 - .05, 7, 3.6, .05, .5, 'cobalto', .01)) for y, w, h in ((1.8, 1.5, 9), (-1.2, .9, 6.4))]; led(-4.6, -4, 2.2, 2, .6, .17); cyl(4.6, -4.02, 2.2, .5, .16, 'grigio', 'y', .04)

def card_reader():                                         # lettore di schede SD / CF
    slab(0, .6, .2, 8.4, 6.4, 1.9, .9, 'antracite', .25); slab(0, .8, 2.1, 6, 4, .06, .6, 'grafite', .02); [slab_f(x, -2.62, 1.2, w, .4, .1, .08, 'gomma', .02) for x, w in ((-2.2, 3), (1.9, 2.6))]; box(-2.2, -4, .95, 2.6, 3, .34, 'cobalto', .08); box(-2.2, -4.2, 1.3, 1.9, 1.8, .04, 'neve', .01); box(-2.2, -5.2, 1.3, 1.9, .4, .05, 'oro', .01); box(1.9, -3.4, 1.05, 1.7, 1.8, .2, 'pece', .05); ball(3.6, -2.6, 1.8, .14, 'verde', (1, .5, 1)); cavo(0, 3.6, 1)
def capture():                                             # scheda di acquisizione HDMI
    slab(0, 0, .2, 10, 7, 1.7, 1, 'pece', .25); slab(0, 0, 1.88, 8.6, 5.6, .08, .7, 'antracite', .02); tube([(-3.9, -3.5, 1.1), (1, -3.5, 1.1)], .1, 'rossoled'); slab_f(3, -3.52, 1.1, 2, .7, .1, .14, 'gomma', .02); slab_f(3, -3.56, 1, 1.5, .3, .08, .08, 'cromo', .01); [tube([(x, 3.4, 1), (x, 5, .9), (x + .8, 6, .3), (x + 3, 6, .24)], .22, 'gomma', True) for x in (-2.4, .4)]; posa(lambda: None)
def dvd_drive():                                           # masterizzatore esterno
    slab(0, .6, .2, 12, 11.6, 1.5, .8, 'pece', .18); slab(0, .6, 1.68, 11, 10.6, .08, .6, 'antracite', .02); box(0, -5, .55, 10.8, 1.6, .5, 'gomma', .08); box(0, -7.6, .55, 10.6, 5, .28, 'antracite', .06); cyl(0, -6.4, .95, 4.3, .1, 'acciaio', 'z', .02); cyl(0, -6.4, 1.02, 3.2, .06, 'perla', 'z', .01); cyl(0, -6.4, 1.05, 1, .1, 'cromo'); cyl(0, -6.4, 1.1, .35, .16, 'gomma')
def pen_tablet():                                          # tavoletta grafica (Wacom, Huion)
    posa(lambda: (slab(0, 0, 0, 15, 9.6, .6, .9, 'pece', .15), slab(1, 0, .58, 11.6, 8, .06, .3, 'antracite', .02), [slab(-6.2, 2.6 - i * 1.1, .56, 1, .8, .16, .16, 'grafite', .05) for i in range(6) if i not in (2, 3)], cyl(-6.2, -.15 + .2, .62, .85, .18, 'grigio', 'z', .05), [box(1 + sx * 5.3, sy * 3.5, .62, .6, .06, .04, 'neve', .01) for sx in (-1, 1) for sy in (-1, 1)], tube([(-2, 1.6, .68), (-.4, .2, .68), (1, 1.4, .68), (2.6, -.6, .68)], .07, 'ledblu', True)), 22)
    o = posa(lambda: (cyl(0, 0, 4, .36, 6.4, 'gomma', 'z', .1), cyl(0, 0, .5, .08, .9, 'grigio', 'z', .02, .34), slab(0, -.34, 3, .3, .2, 1.4, .08, 'grigio', .04)), -30, 34, 0, (2.6, -.9, 1))
def pen_display():                                         # monitor con penna
    posa(lambda: (slab(0, 0, 0, 15, 9.8, .8, .8, 'pece', .18), slab(0, 0, .78, 13.4, 8.2, .06, .3, 'schermo', .02), ball(3.6, 1.6, .86, 1.1, 'oro', (1, 1, .05)), sagoma([(0, -.4), (1.5, -1.4), (3, -.9), (6, -2.4), (6.2, -3.7), (0, -3.7)], .82, .06, 'viola', .02), sagoma([(0, -2.2), (2.4, -1.8), (6, -3), (6.2, -3.8), (0, -3.8)], .86, .06, 'verdino', .02)), 38); [posa(lambda: slab(0, 0, 0, 1.4, .4, 4, .2, 'antracite', .1), -30, loc=(s * 4, 1.6, -2.6)) for s in (-1, 1)]
    posa(lambda: (cyl(0, 0, 4, .34, 6, 'gomma', 'z', .1), cyl(0, 0, .6, .08, 1, 'grigio', 'z', .02, .32)), -16, 30, 0, (2, -2.2, .6))
def stream_deck():                                         # tasti con le figure
    def f():
        slab(0, 0, 0, 11.6, 8, 1.6, 1.1, 'pece', .3)
        for i in range(15): x, y = -4.1 + (i % 5) * 2.05, 2.3 - (i // 5) * 2.05; slab(x, y, 1.5, 1.7, 1.7, .4, .36, ('cobalto', 'rossoled', 'verdino', 'oro', 'viola', 'azzurro', 'corallo', 'petrolio', 'arancio', 'blu', 'menta', 'viola', 'ledblu', 'rosso', 'grafite')[i], .1); (slab(x, y, 1.88, .8, .2, .06, .08, 'neve', .01) if i % 3 == 0 else cyl(x, y, 1.92, .36, .06, 'neve', 'z', .01) if i % 3 == 1 else box(x, y, 1.88, .6, .6, .06, 'neve', .01))
    posa(f, 42)
def ethernet_adapter():                                    # da USB a rete via cavo
    slab(0, 1, .2, 4.4, 7, 2.2, .8, 'acciaio', .25); box(0, -2.5, .5, 2.6, .2, 1.7, 'gomma', .05); [box(-.8 + i * .32, -2.62, 1.6, .14, .06, .4, 'oro', .01) for i in range(6)]; ball(-1.6, -2.5, 2, .16, 'verde', (1, .5, 1)); ball(1.6, -2.5, 2, .16, 'oro', (1, .5, 1)); tube([(0, 4.4, 1.2), (0, 6, 1), (1.6, 7, .4), (4.4, 6, .3), (5.4, 3, .3), (5.4, 0, .3)], .28, 'grigio', True); slab(5.4, -1.2, 0, 1.5, 2.6, .8, .3, 'neve', .12); box(5.4, -3, .18, 1.1, 1.4, .45, 'acciaio', .05)
def wifi_stick():                                          # chiavetta Wi‑Fi con antenna
    slab(0, 1.4, 0, 3.4, 8, 1.4, .7, 'pece', .25); spina(-3.8, .2, 2.4); slab(0, 1, 1.36, 2.2, 3.4, .08, .5, 'petrolio', .02); ball(0, -1.4, 1.42, .2, 'ledblu', (1, 1, .4)); cyl(0, 5.2, 1.1, .55, 1.4, 'antracite', 'x', .1); posa(lambda: cyl(0, 0, 3.6, .42, 7, 'antracite', 'z', .3, .3), -8, loc=(0, 5.2, 1))
def bt_nano():                                             # adattatore minuscolo
    slab(0, 2.6, .1, 5.4, 3.4, 2.4, 1.1, 'pece', .4); spina(-.6, .3, 4.6); slab(0, 2.6, 2.46, 2.6, 2.9, .08, 1, 'blu', .02); runa(0, 2.6, 2.56, .2, .1)
def security_key():                                        # chiave di sicurezza (YubiKey)
    posa(lambda: (slab(0, 1, 0, 4, 8, .8, .8, 'pece', .15), cyl(0, 0, .82, 1.15, .14, 'oro', 'z', .04), ring(0, 0, .88, .75, .05, 'arancio'), slab(0, -4.6, .06, 2.8, 3.8, .64, .2, 'gomma', .06), [box(-.9 + i * .6, -5.2, .68, .36, 2, .05, 'oro', .01) for i in range(4)], ring(0, 3.8, .45, .75, .22, 'cromo')), 32)
def ups():                                                 # gruppo di continuità
    slab(0, 0, .2, 6, 13, 9.4, .7, 'pece', .3); slab_f(0, -6.52, 5.2, 5, 8, .14, .5, 'antracite', .04); display(0, -6.62, 7.2, 3.2, 1.8); cyl(0, -6.66, 4.6, .7, .24, 'verde', 'y', .08); [slab_f(0, -6.6, 2.6 - i * .45, 3.6, .2, .06, .08, 'gomma', .01) for i in range(4)]; fessure(3.02, 0, 9, .5, 1.6, 3, 'antracite'); piedi(2.3, 5.4)
def smartcard_reader():                                    # lettore di tessere (CIE, firma digitale)
    slab(0, .6, .2, 7.6, 7, 1.5, 1.2, 'neve', .3); slab(0, 1.2, 1.66, 5.4, 3.6, .08, .9, 'perla', .02); slab_f(0, -2.92, .95, 6.2, .4, .12, .1, 'gomma', .02); box(0, -4.4, .84, 5.5, 4, .16, 'azzurro', .06); slab(-1.4, -4.2, 1, 1.2, 1, .05, .2, 'oro', .01); box(1.2, -5.4, 1, 2.2, .24, .04, 'neve', .01); ball(2.8, -2.3, 1.75, .17, 'verde'); cavo(0, 4, 1, 'grigio')

# ---- foto e altro
def color_probe():                                         # sonda per calibrare il monitor
    slab(0, 0, .2, 6.4, 7.6, 2.4, 2.9, 'pece', .6); cyl(0, .2, 2.65, 2.2, .3, 'neve', 'z', .08); cyl(0, .2, 2.85, 1.2, .2, 'cromo', 'z', .06); ball(0, .2, 2.85, .85, 'lente', (1, 1, .4)); [ball(1.72 * math.cos(math.radians(k * 45)), .2 + 1.72 * math.sin(math.radians(k * 45)), 2.8, .24, m, (1, 1, .3)) for k, m in enumerate(('rosso', 'arancio', 'oro', 'verde', 'menta', 'azzurro', 'cobalto', 'viola'))]; tube([(0, -3.6, 1.3), (0, -5.2, .8), (1.4, -6.4, .24), (4, -6, .22), (5.6, -4, .22)], .2, 'gomma', True)
def microscope():                                          # microscopio USB
    slab(0, .8, 0, 7, 7, .6, 1.4, 'antracite', .12); slab(0, -.8, .58, 3.4, 3.4, .1, .4, 'neve', .03); cyl(0, 3, 4.6, .34, 8.4, 'cromo'); box(0, 1.8, 5.6, 1.1, 2.8, 1, 'antracite', .15); cyl(0, -.8, 6.4, 1.4, 5, 'pece', 'z', .4); cyl(0, -.8, 5.2, 1.52, .9, 'grafite', 'z', .12); cyl(0, -.8, 3.5, 1.1, 1, 'grigio', 'z', .1, 1.3); ring(0, -.8, 3, .85, .16, 'luce'); ball(0, -2.2, 7.8, .24, 'ledblu', (1, .5, 1)); tube([(0, -.8, 8.8), (0, -.4, 10.2), (1.4, .4, 10.4), (3.4, 1.4, 7), (4.4, 2.4, .3)], .18, 'gomma', True)
def presenter():                                           # telecomando per presentazioni
    posa(lambda: (slab(0, 0, 0, 3.6, 12, 1.7, 1.6, 'pece', .7), cyl(0, 2.6, 1.7, 1, .2, 'antracite', 'z', .06), ring(0, 2.6, 1.78, 1, .08, 'cromo'), slab(0, .4, 1.62, 1.7, 1, .2, .4, 'grafite', .07), slab(0, -1.2, 1.62, 1.7, 1, .2, .4, 'grafite', .07), ball(0, 4.6, 1.7, .22, 'rossoled', (1, 1, .5))), 34, 0, 14, (-1.4, 0, 0)); slab(3.6, -2.4, 0, 1.7, 2, .8, .4, 'pece', .15); box(3.6, -4, .16, 1.2, 1.5, .46, 'acciaio', .05)
def sdr_stick():                                           # chiavetta TV / radio con antenna
    slab(0, .8, 0, 3.4, 7.6, 1.5, .4, 'pece', .2); spina(-4.2, .2, 2.4); slab(0, 1, 1.46, 2.4, 4, .06, .3, 'cobalto', .02); cyl(0, 5, .8, .4, 1, 'oro', 'y', .06); tube([(0, 5.4, .8), (0, 6.6, .7), (2.4, 7.2, .24), (5.2, 6, .24), (5.6, 3.6, .4)], .14, 'gomma', True); cyl(5.6, 2.8, .4, 1.6, .7, 'pece', 'z', .2); cyl(5.6, 2.8, 4.6, .1, 7.8, 'cromo'); ball(5.6, 2.8, 8.5, .2, 'pece')
def action_cam():                                          # action cam
    slab_f(0, 0, 4, 9, 6.6, 3.6, 1.1, 'antracite', .4); slab_f(0, -1.8, 4, 8.2, 5.8, .14, .8, 'pece', .04); slab_f(2.1, -1.95, 4.9, 3.5, 3.5, .4, .6, 'gomma', .12); obiettivo(2.1, -2.1, 4.9, 1.3, 'grafite'); slab_f(-2, -1.92, 4.6, 3, 2.6, .1, .3, 'schermo', .02); slab(-1.8, 0, 7.25, 2, 1.4, .3, .5, 'rosso', .1); ball(-3.6, -1.9, 6.3, .17, 'rossoled', (1, .5, 1)); [box(s * .7, 0, 0, .4, 1.6, 1, 'gomma', .1) for s in (-1, 1)]
def mirrorless():                                          # mirrorless compatta
    slab_f(0, 0, 3.2, 11, 6, 2.6, .8, 'pece', .25); slab_f(-3.9, -1.3, 3, 2.8, 5.6, 1.6, .9, 'nero', .5); slab_f(0, .1, 6.6, 3, 1.4, 2.4, .4, 'pece', .2); slab_f(1, -1.34, 3, 6.6, 4.4, .14, .7, 'gomma', .03); ring(1, -1.5, 3.1, 2.45, .2, 'cromo', (math.pi / 2, 0, 0)); cyl(1, -2.9, 3.1, 2.3, 2.8, 'nero', 'y', .15); [ring(1, -2.2 - i * .3, 3.1, 2.31, .07, 'gomma', (math.pi / 2, 0, 0)) for i in range(5)]; ring(1, -4, 3.1, 2.24, .07, 'arancio', (math.pi / 2, 0, 0)); obiettivo(1, -4.3, 3.1, 1.95, 'pece'); cyl(-3.9, -.6, 6.4, .5, .5, 'cromo', 'z', .1); [cyl(3 + i * 1.5, .1, 6.45, .6, .5, 'antracite', 'z', .1) for i in range(2)]

USB = ('canon_pro canon_large canon_selphy canon_laser hp_designjet hp_laser hp_mfp hp_inkjet epson_photo epson_large epson_ecotank brother_laser label_printer receipt_printer card_printer mitsubishi_photo citizen_photo hiti_photo fuji_lab sinfonia_photo office_copier '
       'epson_v600 epson_a3 epson_doc nikon_coolscan canon_lide canon_scan9000 canon_dr hp_scanjet scansnap plustek_film noritsu_ls noritsu_hs agfa_scan overhead_scan portable_scan barcode_gun film_digitizer '
       'ps4 ps5 xbox_one xbox_elite switch_pro arcade_stick flight_stick blue_yeti snowball shure_mv7 shure_mv5 rode_nt quadcast elgato_wave at2020 logi_c920 logi_brio streamcam razer_kiyo elgato_facecam ptz_cam meeting_bar '
       'headset speakerphone dac usb_mixer midi_keys usb_speakers usb_hub dock samsung_t7 samsung_shield samsung_t9 sandisk_extreme sandisk_pro crucial_x9 crucial_x6 wd_passport_ssd kingston_xs lexar_sl lacie_ssd seagate_ssd nvme_box wd_elements wd_passport seagate_expansion seagate_onetouch toshiba_canvio lacie_rugged transcend_storejet adata_rugged wd_game wd_mybook seagate_desktop hdd_dock card_reader capture dvd_drive pen_tablet pen_display stream_deck ethernet_adapter wifi_stick bt_nano security_key ups smartcard_reader color_probe microscope presenter sdr_stick action_cam mirrorless').split()
