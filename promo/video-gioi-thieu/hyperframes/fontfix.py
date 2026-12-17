import glob
css=open('fonts.css.part').read().rstrip('\n')
for f in glob.glob('compositions/*.html'):
    s=open(f).read()
    if '/*FONTS*/' in s:
        open(f,'w').write(s.replace('/*FONTS*/',css)); print('fonts ->',f)
