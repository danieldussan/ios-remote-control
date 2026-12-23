import pytest

from ios_agent.layout import move_to_folder, summarize


def app(name):
    return {"displayName": name, "bundleIdentifier": name}


def folder(name, *apps):
    return {"displayName": name, "listType": "folder", "iconLists": [[app(a) for a in apps]]}


def test_apps_move_from_pages_and_folders_and_empty_folders_disappear():
    state = [[app("Phone")], [app("A"), folder("tmp", "B")], [folder("Proxy 1", "Z")]]
    new = move_to_folder(state, "Proxy 2", ["A", "B"], page=2)
    assert summarize(new)[1:] == [
        {"page": 1, "icons": []},
        {"page": 2, "icons": [{"folder": "Proxy 1", "apps": ["Z"]}, {"folder": "Proxy 2", "apps": ["A", "B"]}]},
    ]
    assert state[1][0] == app("A")


def test_a_missing_app_changes_nothing():
    with pytest.raises(ValueError, match="hay 0"):
        move_to_folder([[], [app("A")]], "F", ["A", "nope"], page=1)
