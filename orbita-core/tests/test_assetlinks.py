import copy, json, pathlib, tempfile, unittest
from deploy import assetlinks as dal

class Links(unittest.TestCase):
    def test_release(self):
        raw = (pathlib.Path(__file__).resolve().parents[1]/'web/public'/dal.REL).read_bytes()
        dal.verify('200','application/json; charset=utf-8',raw)
        self.assertEqual(json.loads(raw),[dal.EXPECTED])
        for status,mime,body in [('301','application/json',raw),('401','application/json',raw),
                                 ('200','text/html',raw),('200','application/json',b'<html>')]:
            with self.assertRaises(ValueError):
                dal.verify(status,mime,body)
        for key in ['package_name','sha256_cert_fingerprints','namespace']:
            bad=copy.deepcopy(dal.EXPECTED)
            del bad['target'][key]
            self.assertFalse(dal.valid([bad]))
        for relation in dal.EXPECTED['relation']:
            bad=copy.deepcopy(dal.EXPECTED)
            bad['relation'].remove(relation)
            self.assertFalse(dal.valid([bad]))

    def test_preserve(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d)
            (root/'index.html').touch()
            path=root/dal.REL
            path.parent.mkdir()
            path.write_text('[{"other":true}]')
            dal.install(root)
            dal.install(root)
            self.assertEqual(json.loads(path.read_text()),[{"other":True},dal.EXPECTED])
