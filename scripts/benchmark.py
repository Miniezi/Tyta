import concurrent.futures
import statistics
import sys
import time
import urllib.request

def request(i):
    start = time.perf_counter()
    with urllib.request.urlopen('http://127.0.0.1:8793/' + ('health' if i % 2 else 'api/state'), timeout=8) as response:
        response.read()
    return (time.perf_counter()-start)*1000

if __name__=='__main__':
    count, clients=map(int,sys.argv[1:])
    start=time.perf_counter()
    with concurrent.futures.ThreadPoolExecutor(clients) as pool:
        durations=sorted(pool.map(request,range(count)))
    print(f'{count} requests, {count/(time.perf_counter()-start):.1f} req/s, p50 {statistics.median(durations):.1f} ms, p95 {durations[int(.95*(count-1))]:.1f} ms')
