"""Draft preparation never authorizes or consumes arbitrary runtime files."""
from pathlib import Path
import copy
import hashlib
import json
import tempfile
import unittest
from unittest.mock import patch

import draft_source_built as d
import source_built_provider as provider
import source_built_privacy as privacy
import portable_pipeline as pipeline
import test_source_built_provider as fixture

ROOT=Path(__file__).resolve().parent

class DraftTests(unittest.TestCase):
    def write(self,path,value):
        path.write_bytes(d.encoded(value));return path
    def make_case(self):
        suite=fixture.Tests();case=suite.setup_case();self.addCleanup(suite.doCleanups)
        comp_rows=[]
        for comp,cfg in zip(case.manifest["components"],case.config["components"]):
            result={k:cfg[k] for k in ("id","version","source_sha256","build_recipe_sha256","configure_argv","build_argv")}
            result.update(schema=1,target=d.TARGET,compiler_sha256=case.config["compiler_sha256"],
                          dlls=[{k:row[k] for k in ("name","bytes","sha256","imports","linked_components")}
                                for row in case.manifest["dlls"] if row["component"]==comp["id"]])
            p=self.write(case.f.src/(comp["id"]+"-build.json"),result)
            comp_rows.append({k:comp[k] for k in ("id","version","source_origin","files")}|{"build_receipt":fixture.entry(p)})
        license=case.f.src/"project-license.txt"
        license.write_bytes((case.workspace/"LICENSE").read_bytes())
        plan={"schema":1,"target":d.TARGET,"features":copy.deepcopy(case.manifest["build_flags"]),
              "toolchain":{"compiler":case.config["compiler"],"version":case.config["version"],
                           "compiler_sha256":case.config["compiler_sha256"],
                           "source_receipt":case.manifest["toolchain"]["source_receipt"]},
              "components":comp_rows,"dynamic_roots":case.manifest["dynamic_roots"],
              "project":{"git_commit":"f"*40,"app_sha256":case.args.binary_sha256,
                         "source":{"file":case.review["project_source"]["file"]},
                         "license":fixture.entry(license),"notices":{"file":case.review["notices"]["file"]},
                         "console_inspector_sha256":case.review["console_inspector_sha256"],
                         "package_script_sha256":case.args.package_script_sha256},
              "private_evidence":case.provider["private_evidence"]}
        return case,plan
    def generate(self,case,plan):
        plan_path=self.write(case.scratch/"selection.json",plan)
        inputs=d.Inputs(case.f.src,plan_path)
        result=d.build_drafts(plan,inputs,ROOT);inputs.recheck()
        return result
    def test_exact_drafts_reject_until_explicit_external_review(self):
        c,plan=self.make_case()
        docs=self.generate(c,plan)
        reordered=copy.deepcopy(plan);reordered["components"].reverse()
        for row in reordered["components"]:row["files"].reverse()
        self.assertEqual(self.generate(c,reordered),docs)
        for name,value in docs.items():
            ref=docs["DRAFT-INDEX.json"]["draft_files"].get(name)
            if ref:self.assertEqual(ref["sha256"],hashlib.sha256(d.encoded(value)).hexdigest())
        m=docs["runtime-build.draft.json"];review=docs["provider-review.draft.json"];common=docs["common-review.draft.json"]
        for flag in d.PROVIDER_CHECKS:self.assertIs(review["review"][flag],False)
        for flag in d.COMMON_CHECKS:self.assertIs(common["review"][flag],False)
        self.assertEqual(review["manifest_sha256"],d.hash_bytes(d.encoded(m)))
        self.assertIsNone(review["privacy_receipt_sha256"])
        self.assertTrue(docs["DRAFT-INDEX.json"]["structural_gaps"]["runtime_privacy_receipt_pending"])
        cfg=m["toolchain"]["config_receipt"]
        self.write(c.f.src/cfg["file"],docs[cfg["file"]])
        self.write(c.root/"runtime-build.json",m)
        self.write(c.args.provider_review,review)
        with self.assertRaisesRegex(ValueError,"review-incomplete"):
            provider.prepare(c.args.binary,c.root,c.args.provider_review,pipeline.a.sha(c.args.provider_review),c.f.src,fixture.Validator(),"f"*40)
        with self.assertRaisesRegex(ValueError,"human-review-incomplete"):
            pipeline.common_review(common,common["inventory"])
        # Positive interface test ONLY on fictional synthetic fixtures: independent
        # test supplies review conclusions. The generator never writes any of them.
        review["review"].update(dict.fromkeys(d.PROVIDER_CHECKS,True),scope="private-development-recipients",reviewer="synthetic test only",non_dll_runtime_required=False)
        # Actual builder-side scan on the synthetic DLL files, bound to the
        # exact final manifest bytes; the draft generator never emits this.
        manifest=c.root/"runtime-build.json"
        receipt=privacy.create_receipt(manifest,review["manifest_sha256"],c.runtime_dir,
                                       ["/synthetic/private-builder"])
        receipt_path=c.root/privacy.RECEIPT_NAME
        receipt_path.write_bytes(privacy.encoded(receipt))
        review["privacy_receipt_sha256"]=pipeline.a.sha(receipt_path)
        self.write(c.args.provider_review,review)
        actual=provider.prepare(c.args.binary,c.root,c.args.provider_review,pipeline.a.sha(c.args.provider_review),c.f.src,fixture.Validator(),"f"*40)
        common["provider_review_sha256"]=pipeline.a.sha(c.args.provider_review)
        common["review"].update(dict.fromkeys(d.COMMON_CHECKS,True),scope="private-development-recipients",reviewer="synthetic test only",non_dll_runtime_required=False)
        common["project_source"]["matches_executable_reviewed"]=True
        common["stored_fixture"].update(dict.fromkeys(d.FIXTURE_CHECKS,True))
        pipeline.common_review(common,actual.inventory)
    def test_partial_plan_reports_gaps_instead_of_approving(self):
        c,plan=self.make_case();plan["private_evidence"]=[];plan["features"]["native_wasapi"]=False
        plan["components"]=[x for x in plan["components"] if x["id"]=="ffmpeg"]
        docs=self.generate(c,plan)
        gaps=docs["DRAFT-INDEX.json"]["structural_gaps"]
        self.assertEqual(gaps["missing_core_components"],["mpv"])
        self.assertTrue(gaps["missing_libmpv"]);self.assertEqual(gaps["features_not_observed"],["native_wasapi"])
        self.assertEqual(set(gaps["missing_review_evidence"]),provider.EVIDENCE)
        self.assertTrue(gaps["runtime_privacy_receipt_pending"])
        self.assertIn("libwinpthread-1.dll",docs["DRAFT-INDEX.json"]["dependency_review"]["imports_without_component_receipt"])
    def test_multiple_explicit_records_from_one_pinned_aggregate(self):
        c,plan=self.make_case()
        records=[json.loads((c.f.src/x["build_receipt"]["file"]).read_text()) for x in plan["components"]]
        separate=self.generate(c,plan)
        bundle=self.write(c.f.src/"actual-bundle.json",
                          {"compiler_version":"synthetic compiler 14","target":d.TARGET,
                           "scope":"synthetic test metadata only","records":records})
        for comp in plan["components"]:
            comp["build_receipt"]=fixture.entry(bundle)|{"record":comp["id"]}
        aggregate=self.generate(c,plan)
        # Exact same runtime/config and unapproved-review documents; only draft
        # index changes to preserve distinct original receipt identity.
        for name in separate:
            if name!="DRAFT-INDEX.json":self.assertEqual(separate[name],aggregate[name])
        self.assertEqual(len({r["receipt"]["sha256"] for r in aggregate["DRAFT-INDEX.json"]["source_build_receipts"]}),1)
        subset=copy.deepcopy(plan);subset["components"]=subset["components"][:1]
        report=self.generate(c,subset)["DRAFT-INDEX.json"]
        self.assertEqual(report["structural_gaps"]["unselected_receipt_members"],
                         {"actual-bundle.json":sorted(r["id"] for r in records[1:])})
        plan["components"][0]["build_receipt"]["record"]=plan["components"][1]["id"]
        with self.assertRaises(ValueError):self.generate(c,plan)

    def test_aggregate_cannot_alias_source_or_receipt_roles(self):
        c,plan=self.make_case()
        comp=plan["components"][0]
        record=json.loads((c.f.src/comp["build_receipt"]["file"]).read_text())
        bundle=self.write(c.f.src/"bundle.json",{"compiler_version":"synthetic","target":d.TARGET,"scope":"synthetic","records":[record]})
        comp["build_receipt"]=fixture.entry(bundle)|{"record":comp["id"]}
        plan["project"]["source"]={"file":bundle.name}
        with self.assertRaises(ValueError):self.generate(c,plan)

    def test_explicit_input_rejection_does_not_read_runtime(self):
        for fault in ("path","runtime","digest","alias","hardlink","receipt-binding","compiler","output-name","bad-argv","approval-key"):
            with self.subTest(fault=fault):
                c,plan=self.make_case();comp=plan["components"][0]
                if fault=="path":comp["files"][0]["input"]={"file":"../outside.tar"}
                elif fault=="runtime":comp["files"][0]["input"]={"file":"any.dll"}
                elif fault=="digest":comp["files"][0]["input"]["sha256"]="0"*64
                elif fault=="alias":plan["project"]["source"]={"file":comp["files"][0]["input"]["file"]}
                elif fault=="hardlink":
                    import os
                    path=c.f.src/comp["files"][0]["input"]["file"]
                    os.link(path,c.f.src/"alias.txt")
                elif fault=="compiler":plan["toolchain"]["compiler_sha256"]="0"*64
                elif fault=="approval-key":plan["approved"]=True
                else:
                    path=c.f.src/comp["build_receipt"]["file"];r=json.loads(path.read_text())
                    if fault=="receipt-binding":r["source_sha256"]="0"*64
                    elif fault=="output-name":r["dlls"][0]["name"]="private.exe"
                    elif fault=="bad-argv":r["configure_argv"]=[]
                    self.write(path,r);comp["build_receipt"]=fixture.entry(path)
                with self.assertRaises((ValueError,OSError)):self.generate(c,plan)
    def test_cli_writes_draft_names_only_and_refuses_overwrite(self):
        c,plan=self.make_case();path=self.write(c.scratch/"selection.json",plan)
        target=c.scratch/"source-built-drafts"
        argv=["draft","--plan",str(path),"--plan-sha256",pipeline.a.sha(path),"--source-dir",str(c.f.src),"--output",str(target)]
        d.main(argv)
        self.assertEqual({x.name for x in target.iterdir()},
                         {"runtime-build.draft.json","source-build-config.receipt.draft.json","provider-review.draft.json","common-review.draft.json","DRAFT-INDEX.json"})
        with self.assertRaises(ValueError):d.main(argv)
    def test_link_receipt_metadata_is_not_normalized_build_proof(self):
        r={"scope":"synthetic cross-link metadata","dlls":[{"name":"avutil-60.dll","format":"pei-x86-64","bytes":42,
             "sha256":"a"*64,"static_import_names":["KERNEL32.dll","libwinpthread-1.dll"]}]}
        result=d.metadata_link_receipt(r)
        self.assertIn("delay imports",result["scope"])
        self.assertEqual(result["dlls"][0]["recorded_static_import_names"],["kernel32.dll","libwinpthread-1.dll"])
        self.assertNotIn("configure_argv",result);self.assertNotIn("build_flags",result)

if __name__=="__main__":unittest.main()
