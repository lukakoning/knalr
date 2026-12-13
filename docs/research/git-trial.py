from pathlib import Path
import os,subprocess
import tempfile
root=Path(tempfile.mkdtemp(prefix="r-complexity-demo-"))
print("Temporary Git repository",root)
def cmd(*args,check=True):
    return subprocess.run(list(args),cwd=root,text=True,capture_output=True,check=check,env=dict(os.environ,GIT_CONFIG_NOSYSTEM="1",GIT_CONFIG_GLOBAL=os.devnull))
def git(*args):
    return cmd("git",*args).stdout.strip()
git('init','-q')
rows=Path(__file__).with_name("cases.py").read_text(encoding="utf-8").split('\n\n\n')
def f(i): return rows[i].replace(['nested','guards','chain','alternate','extract','helper','silence','copied'][i]+'(', 'accept(')
def write(src):
    (root/'check.py').write_text(src+'\n')
def base(src):
    write(src)
    git('add','check.py')
    tree=git('write-tree')
    sha=git('-c','user.name=LocalFixture','-c','user.email=local@example.invalid','commit-tree',tree,'-m','synthetic')
    git('update-ref','HEAD',sha)
def check(label,src,staged=False):
    write(src)
    result=cmd('uvx','--quiet','--from','complexipy==9.0.0','complexipy','check.py','--max-complexity-allowed','3','--plain',*(['--staged'] if staged else ['--diff','HEAD']),check=False)
    print(label, result.returncode,result.stdout, result.stderr)
base(f(1))
check('worse',f(0))
git('add','check.py')
check('staged worse with working tree repaired',f(1),True)
check('copy',f(1)+'\n\n\n'+rows[-1])
check('extract',f(4)+'\n\n\n'+rows[5])
check('silence','def accept(a, b, c):\n    try:\n        return a and b and c\n    except Exception:\n        return None')
check('invalid','def accept(a, b, c):\n    if:')
base(f(0))
check('unchanged legacy','# unrelated note\n'+f(0))
check('rename',rows[0])
check('improve',f(1))
