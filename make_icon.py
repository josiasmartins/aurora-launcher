from PIL import Image, ImageDraw, ImageFilter
import math
S=1024
img=Image.new("RGBA",(S,S),(0,0,0,0))
# rounded gradient background
bg=Image.new("RGBA",(S,S))
px=bg.load()
for y in range(S):
    for x in range(S):
        t=(x*0.4+y*0.9)/(S*1.3)
        c1=(18,16,48); c2=(92,40,190); c3=(0,190,220)
        if t<0.6:
            k=t/0.6; c=tuple(int(c1[i]+(c2[i]-c1[i])*k) for i in range(3))
        else:
            k=(t-0.6)/0.4; c=tuple(int(c2[i]+(c3[i]-c2[i])*k) for i in range(3))
        px[x,y]=c+(255,)
mask=Image.new("L",(S,S),0)
ImageDraw.Draw(mask).rounded_rectangle((32,32,S-32,S-32),radius=230,fill=255)
img.paste(bg,(0,0),mask)
# aurora ribbons
glow=Image.new("RGBA",(S,S),(0,0,0,0))
d=ImageDraw.Draw(glow)
for off,col in ((0,(80,255,200,170)),(70,(140,120,255,150)),(140,(255,120,220,110))):
    pts=[]
    for i in range(0,S+1,8):
        y=470+off*0.8+110*math.sin(i/S*math.pi*2+off/90)-60*math.cos(i/S*math.pi*3)
        pts.append((i,y))
    d.line(pts,fill=col,width=70,joint="curve")
glow=glow.filter(ImageFilter.GaussianBlur(38))
clip=Image.new("RGBA",(S,S),(0,0,0,0)); clip.paste(glow,(0,0),mask)
img=Image.alpha_composite(img,clip)
# play triangle
tri=Image.new("RGBA",(S,S),(0,0,0,0))
td=ImageDraw.Draw(tri)
cx,cy,r=530,512,250
pts=[(cx-r*0.62,cy-r),(cx-r*0.62,cy+r),(cx+r*1.05,cy)]
sh=Image.new("RGBA",(S,S),(0,0,0,0)); ImageDraw.Draw(sh).polygon([(x+10,y+22) for x,y in pts],fill=(0,0,0,140))
sh=sh.filter(ImageFilter.GaussianBlur(22))
img=Image.alpha_composite(img,sh)
td.polygon(pts,fill=(255,255,255,255))
# rounded corners of triangle via slight blur+threshold
a=tri.split()[3].filter(ImageFilter.GaussianBlur(14)).point(lambda v:255 if v>128 else 0).filter(ImageFilter.GaussianBlur(1.5))
tri2=Image.new("RGBA",(S,S),(255,255,255,255)); tri2.putalpha(a)
img=Image.alpha_composite(img,tri2)
img.save("assets/icon.png")
img.resize((256,256),Image.LANCZOS).save("assets/icon256.png")
img.save("assets/icon.ico",sizes=[(256,256),(128,128),(64,64),(48,48),(32,32),(16,16)])
