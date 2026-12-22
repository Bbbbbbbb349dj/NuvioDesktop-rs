import importlib.util
import pathlib
import unittest
spec=importlib.util.spec_from_file_location('selector',pathlib.Path(__file__).with_name('check-login-ocr.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)

def row(label,x,y,line,conf=95):
    return dict(level='5',text=label,conf=str(conf),left=str(x),top=str(y),width='70',height='22',
                page_num='1',block_num='1',par_num='1',line_num=str(line))
def positive():
    return [row('Welcome',90,200,1),row('Back',170,200,1),row('Email',90,290,2),
            row('Password',90,360,3),row('Sign',90,440,4),row('In',170,440,4)]
class Test(unittest.TestCase):
    def test_exact_login_form(self): self.assertTrue(m.check(positive(),800,981))
    def test_duplicate_email(self): self.assertFalse(m.check(positive()+[row('Email',220,600,5)],800,981))
    def test_no_password(self): self.assertFalse(m.check([r for r in positive() if r['text']!='Password'],800,981))
    def test_wrong_order(self):
        rows=positive();rows[3]['top']='100'
        self.assertFalse(m.check(rows,800,981))
    def test_outside_crop(self):
        rows=positive();rows[3]['left']='900'
        self.assertFalse(m.check(rows,800,981))
    def test_weak_confidence(self):
        rows=positive();rows[3]['conf']='10'
        self.assertFalse(m.check(rows,800,981))
if __name__=='__main__':unittest.main()
