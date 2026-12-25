-- What the user asks of a computer from another of their devices (docs/contracts.md §10): the summary of a meeting.

-- Of the device that asks: JSON [{id, report, to, at}], the name of each ask, the meeting's, the computer's, and when.
ALTER TABLE sync_devices ADD COLUMN asks TEXT NOT NULL DEFAULT '[]';

-- Of the computer that is asked: JSON [{ask, state}], what became of each, for as long as it is asked.
ALTER TABLE sync_devices ADD COLUMN answers TEXT NOT NULL DEFAULT '[]';
