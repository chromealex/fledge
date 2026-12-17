"""N tasks, due after 0 to 99 ms, with asyncio's loop.call_later; waits for all. Usage: timers.py N"""
import asyncio, sys

async def main(n):
    loop, left = asyncio.get_running_loop(), [n]
    done = loop.create_future()
    def task():
        left[0] -= 1
        if not left[0]:
            done.set_result(None)
    for i in range(n):
        loop.call_later((i % 100) / 1000, task)
    await done
    print(n)

asyncio.run(main(int(sys.argv[1])))
