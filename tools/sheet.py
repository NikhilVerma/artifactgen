"""Contact sheet: sheet.py out.jpg cols cellw img..."""
import sys
from PIL import Image,ImageDraw
out,cols,w=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); fs=sys.argv[4:]; h=w*3//4
S=Image.new("RGB",(cols*w,-(-len(fs)//cols)*h))
for i,f in enumerate(fs):
    im=Image.open(f).convert("RGB"); im.thumbnail((w,h)); x,y=i%cols*w,i//cols*h
    S.paste(im,(x+(w-im.width)//2,y)); ImageDraw.Draw(S).text((x+4,y+4),f.split("/")[-1],fill=(255,255,0))
S.save(out,quality=88)
