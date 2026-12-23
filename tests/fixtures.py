"""Create a new, isolated fixture. No removal of existing paths."""
from pathlib import Path
import tempfile,sys
root=Path(tempfile.mkdtemp(prefix="viter-"))
(root/".viter-test").write_text("Viter Files test v1")
files=root/"Files"
files.mkdir()
for folder in ["Зображення","Аудіо","Дизайн","Матеріали","Проєкти"]:
    (files/folder).mkdir()
for i,(name,length) in enumerate(zip(["Полонина.png","Мотив.png","Карпати.jpg","Слайди.pdf","Договір.pdf","Шрифти.zip","Зображення/Полонина.png"],[4800000,1300000,6400000,2100000,1800000,8400000,100])):
    (files/name).write_bytes(bytes([i+1])*length)
# Real raster fixtures with reproducible byte lengths.
import struct,zlib,math
def block(kind,payload):
    return struct.pack(">I",len(payload))+kind+payload+struct.pack(">I",zlib.crc32(kind+payload))
for filename,size,palette in [("Полонина.png",4800000,[(139,190,238),(223,244,236),(50,121,140),(26,79,75)]),("Мотив.png",1300000,[(254,217,164),(255,236,180),(221,112,97),(91,66,122)])]:
    body=bytearray()
    for y in range(300):
        body.append(0)
        for x in range(480):
            k=3 if y>220+35*math.sin(x/71) else 2 if y>153+29*math.sin(x/42) else 1 if (x-345)**2+(y-94)**2<1600 else 0
            body.extend(palette[k])
    data=b"\x89PNG\r\n\x1a\n"+block(b"IHDR",struct.pack(">IIBBBBB",480,300,8,2,0,0,0))+block(b"IDAT",zlib.compress(body))+block(b"IEND",b"")
    (files/filename).write_bytes(data.ljust(size,b"\0"))
(files/"Зображення/Полонина.png").write_bytes((files/"Мотив.png").read_bytes())
for name in ["Їжак 02.txt","Звіт 10.txt","Звіт 2.txt","Читати.md","Календар.csv","Сценарій.rs","Нотатки.txt","Вітер.txt","Палітра.json","Місто.txt","Додаток.txt"]:
    (files/name).write_text("Ґанок, їжак, Європа.\nМандрівка Карпатами.\nViter Files",encoding="utf-8")
for i in range(int(sys.argv[1]) if len(sys.argv)>1 else 0):
    (files/f"Test {i}.txt").touch()
import zipfile
with zipfile.ZipFile(files/"Алгоритми.docx", "w", zipfile.ZIP_DEFLATED) as doc:
    doc.writestr("word/document.xml", """<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
    <w:p><w:r><w:t>Алгоритм двійкового пошуку</w:t></w:r></w:p><w:p/>
    <w:p><w:r><w:t>У відсортованому списку порівнюємо потрібне значення із середнім елементом.</w:t></w:r></w:p><w:p/>
    <w:p><w:r><w:t>1. Знаходимо середину списку.</w:t></w:r></w:p>
    <w:p><w:r><w:t>2. Відкидаємо половину, де значення бути не може.</w:t></w:r></w:p>
    <w:p><w:r><w:t>3. Повторюємо пошук, поки не знайдемо елемент або список не стане порожнім.</w:t></w:r></w:p>
    </w:body></w:document>""")
import sqlite3, subprocess, shutil
(files/"Палітра.json").write_text('{"theme":"Viter","colors":["blue","purple"],"settings":{"compact":true}}',encoding="utf-8")
with sqlite3.connect(files/"Бібліотека.sqlite") as db:
    db.executescript("CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT); INSERT INTO books(title) VALUES ('Лісова пісня'),('Кобзар');")
if shutil.which("git"):
    subprocess.run(["git","init","-q",str(root)],check=True)
    subprocess.run(["git","-C",str(root),"add","--","Files/Вітер.txt"],check=True)
print(root)
