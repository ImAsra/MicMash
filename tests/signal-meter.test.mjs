import test from 'node:test'
import assert from 'node:assert/strict'
import { meterLevel, signalIntervalMs } from '../src/signal-meter.ts'

test('Windows and Linux meters clear on the first silent reading without display decay', () => {
  assert.equal(signalIntervalMs,250)
  assert.deepEqual([-6,null,-20,undefined,-90,0,-Infinity,NaN].map(meterLevel),[-6,-80,-20,-80,-80,0,-80,-80])
})
