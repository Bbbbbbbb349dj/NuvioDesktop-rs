import unittest
from parse_results import discover, verify

def listing(n=86):
    return "".join(f"a::real_desktop_{i}: test\n" for i in range(n)) + f"\n{n} tests, 0 benchmarks\n"

def output(names, statuses=None):
    statuses = statuses or ["ok"] * len(names)
    p, f, i = (statuses.count(s) for s in ("ok", "FAILED", "ignored"))
    flag = "FAILED" if f else "ok"
    return (f"running {len(names)} tests\n"
            + "".join(f"test {n} ... {s}\n" for n,s in zip(names,statuses))
            + f"test result: {flag}. {p} passed; {f} failed; {i} ignored; 0 measured; 100 filtered out; finished in 40.1s\n")

class ParserTests(unittest.TestCase):
    def setUp(self):
        self.names = discover(listing())
        self.ok = output(self.names)
    def test_exact(self):
        self.assertTrue(verify(self.names, self.ok, 0)["passed"])
    def test_minimum_and_duplicate_listing(self):
        for x in (listing(85), listing().replace("a::real_desktop_1: test", "a::real_desktop_0: test")):
            with self.assertRaises(ValueError): discover(x)
    def test_truncation(self):
        for x in ("\n".join(self.ok.splitlines()[:-1]), self.ok.splitlines()[0]):
            with self.assertRaises(ValueError): verify(self.names, x, 0)
    def test_missing_and_duplicate(self):
        line=f"test {self.names[0]} ... ok\n"
        for x in (self.ok.replace(line,""), self.ok.replace(line,line*2)):
            with self.assertRaises(ValueError): verify(self.names,x,0)
    def test_mixed_failure(self):
        r=verify(self.names, output(self.names, ["ok"]*84+["FAILED","ignored"]),101)
        self.assertFalse(r["passed"]); self.assertEqual((r["passed_count"],r["failed_count"],r["ignored_count"]),(84,1,1))
    def test_wrong_exit(self):
        self.assertFalse(verify(self.names,self.ok,101)["passed"])
    def test_malformed_summary_and_unexpected(self):
        for x in (self.ok.replace("86 passed","85 passed"), self.ok.replace(self.names[0],"unknown::real_desktop_999")):
            with self.assertRaises(ValueError): verify(self.names,x,0)
    def test_no_raw_log_egress(self):
        r=verify(self.names, self.ok+"synthetic arbitrary message never copied\n",0)
        self.assertNotIn("synthetic",str(r))

if __name__=="__main__":
    unittest.main()
