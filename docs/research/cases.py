def nested(a, b, c):
    if a:
        if b:
            if c:
                return True
    return False


def guards(a, b, c):
    if not a:
        return False
    if not b:
        return False
    if not c:
        return False
    return True


def chain(a, b, c):
    return a and b and c


def alternate(a, b, c):
    return a and b or c


def extract(a, b, c):
    if a:
        return helper(b, c)
    return False


def helper(b, c):
    if b:
        if c:
            return True
    return False


def silence(fn):
    try:
        return fn()
    except Exception:
        return None


def copied(a, b, c):
    if not a:
        return False
    if not b:
        return False
    if not c:
        return False
    return True
