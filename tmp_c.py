import sqlite3
c = sqlite3.connect('file:C:/Users/gedasio.filho/.claude/jobs/8d9a5030/tmp/r5.db?mode=ro', uri=True)
rows = c.execute(
    "select name, unsupported_reason, oracle_text from cards where playable=0 and lower(oracle_text) like ? and lower(oracle_text) like ?",
    ('%as long as%', '%otherwise%'),
).fetchall()
print('count', len(rows))
for n, r, t in rows[:25]:
    print('---', n, '|', r)
    print(t.encode('ascii', 'replace').decode())
    print()
