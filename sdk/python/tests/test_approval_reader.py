"""Offline tests of the sole stdio reader. No process is launched."""

import unittest
from unittest.mock import Mock

from openai_polyact.client import PolyActClient
from openai_polyact.errors import TransportClosedError

COMMAND = "item/commandExecution/requestApproval"
EDIT = "item/fileChange/requestApproval"


class ApprovalReaderTests(unittest.TestCase):
    def test_unconfigured_approvals_decline_and_explicit_handler_can_accept(self):
        for method in (COMMAND, EDIT):
            request = {"id": 1, "method": method, "params": {}}
            self.assertEqual(
                PolyActClient()._handle_server_request(request), {"decision": "decline"}
            )
            accepted = PolyActClient(approval_handler=lambda *_: {"decision": "accept"})
            self.assertEqual(accepted._handle_server_request(request), {"decision": "accept"})

    def test_handler_failure_does_not_take_down_the_reader(self):
        for failure in (ValueError("private details"), {"bad": object()}, None):
            client = PolyActClient(
                approval_handler=Mock(side_effect=[failure, {"decision": "accept"}])
            )
            waiting = client._router.create_response_waiter("other")
            client._read_message = Mock(
                side_effect=[
                    {"id": 1, "method": COMMAND},
                    {"id": 2, "method": EDIT},
                    {"id": "other", "result": {"ok": True}},
                    TransportClosedError("end"),
                ]
            )
            client._write_message = Mock()
            client._reader_loop()
            self.assertEqual(waiting.get_nowait(), {"ok": True})
            self.assertEqual(
                [call.args[0] for call in client._write_message.call_args_list],
                [
                    {"id": 1, "result": {"decision": "decline"}},
                    {"id": 2, "result": {"decision": "accept"}},
                ],
            )

    def test_unknown_server_request_failure_omits_exception_details(self):
        client = PolyActClient(approval_handler=Mock(side_effect=ValueError("private data")))
        client._read_message = Mock(
            side_effect=[{"id": 7, "method": "unknown/request"}, TransportClosedError("end")]
        )
        client._write_message = Mock()
        client._reader_loop()
        client._write_message.assert_called_once_with(
            {"id": 7, "error": {"code": -32603, "message": "Request handler failed"}}
        )

    def test_terminal_failure_rejects_late_waiters_without_writing(self):
        client = PolyActClient()
        pending = client._router.create_response_waiter("before")
        client._router.fail_all(TransportClosedError("end"))
        client._write_message = Mock(side_effect=AssertionError("late write"))
        self.assertIsInstance(pending.get_nowait(), TransportClosedError)
        with self.assertRaises(TransportClosedError):
            client._request_raw("thread/read")
        client._write_message.assert_not_called()
        with self.assertRaises(TransportClosedError):
            client._router.subscribe_turn("turn")
        with self.assertRaises(TransportClosedError):
            client._router.register_login("login")
        with self.assertRaises(TransportClosedError):
            client._router.reserve_goal("thread")
        self.assertEqual(client._router._response_waiters, {})
