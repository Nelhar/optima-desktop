"""Evaluate one visible-v1 report from stdin. No data collection or Win32 calls.

See docs/resource-budgets.md for the sampling contract and units.
"""
import json
import sys


LIMITS = {
    'idle_ws_bytes': 50 << 20,
    'active_ws_bytes': 100 << 20,
    'private_bytes': 30 << 20,
    'idle_cpu_ppm': 1000,
    'first_visible_ns': 100_000_000,
    'reaction_ns': 16_000_000,
}


def value_for(name, raw):
    if name.startswith('idle_'):
        if not isinstance(raw, list) or len(raw) != 2:
            return None
    elif name == 'reaction_ns':
        if not isinstance(raw, list) or len(raw) < 100:
            return None
    else:
        raw = [raw]
    lo, hi = (0, 1_000_000) if name == 'idle_cpu_ppm' else (1, 2**64 - 1)
    if any(type(x) is not int or not lo <= x <= hi for x in raw):
        return None
    if name == 'reaction_ns':
        return sorted(raw)[(95 * len(raw) - 1) // 100]
    return max(raw)


def evaluate(record):
    if not isinstance(record, dict) or record.get('scope') != 'visible-v1':
        record = {}
    metrics = {}
    for name, limit in LIMITS.items():
        value = value_for(name, record.get(name))
        status = 'not_measured' if value is None else 'over' if value > limit else 'within'
        metrics[name] = dict(limit=limit, value=value, status=status)
    states = {item['status'] for item in metrics.values()}
    overall = next(s for s in ('over', 'not_measured', 'within') if s in states)
    return dict(status=overall, metrics=metrics)


def unique_fields(pairs):
    record = dict(pairs)
    if len(record) != len(pairs):
        raise ValueError('duplicate field')
    return record


if __name__ == '__main__':
    try:
        result = evaluate(json.load(sys.stdin, object_pairs_hook=unique_fields))
    except ValueError as exc:
        print(f'Invalid report: {exc}', file=sys.stderr)
        sys.exit(3)
    print(json.dumps(result, indent=2))
    sys.exit({'within': 0, 'over': 1, 'not_measured': 2}[result['status']])
