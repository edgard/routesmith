import unittest

import review


class ReviewTiming(unittest.TestCase):
    def test_correct_frame_required_for_every_event_and_usable_plan(self):
        trace = ['DISPLAY 144 2', 'DONE 19']
        for kind, first in [('open', 1), ('category', 101), ('field', 201),
                            ('ready', 1201), ('detail', 301), ('scroll', 400)]:
            for i in range(32):
                start = i * 10
                trace.append(f'INPUT {kind} {first+i} {start}')
                trace.append(f'FRAME {start+7} {first+i}')
        result = review.trial(trace, (144, 2))
        self.assertEqual(result['field']['p95'], 7)
        self.assertEqual(result['scroll']['p95'], 10)
        for missing in ('FRAME 7 1', 'FRAME 37 1204', 'FRAME 317 431'):
            with self.assertRaisesRegex(ValueError, 'Missing correct'):
                review.trial([line for line in trace if line != missing], (144, 2))
        for invalid in ('ERROR stalled', 'DISPLAY 60 2', 'DONE 80', 'INPUT field 201 0'):
            with self.assertRaises(ValueError):
                review.trial(trace + [invalid], (144, 2))
