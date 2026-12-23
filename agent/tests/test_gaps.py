from ios_agent.gaps import icon_center, locate, plan

SIZE = (591, 1280)


def app(name):
    return {"displayName": name, "bundleIdentifier": name}


def test_labels_are_matched_to_cells():
    page = [app("Proxy 1"), app("\u200eWAB 2")]
    labels = [("Proxy1", 90, 217), ("WAB 2", 500, 960), ("Buscar", 305, 1065)]
    assert locate(page, labels, *SIZE) == {"Proxy 1": 0, "\u200eWAB 2": 23}
    assert locate(page, labels[:1], *SIZE) is None


def test_a_name_the_ocr_missed_is_placed_between_its_neighbours():
    page = [app("a"), app("b"), app("c")]
    assert locate(page, [("a", 90, 217), ("c", 363, 217)], *SIZE) == {"a": 0, "b": 1, "c": 2}
    # Con un hueco entre ambos hay dos sitios posibles: no se adivina.
    assert locate(page, [("a", 90, 217), ("c", 500, 217)], *SIZE) is None
    assert icon_center(23, *SIZE) == (499, 891)


def test_floating_icons_go_last_and_return_to_their_cells():
    a, b, corner_left, corner_right = app("a"), app("b"), app("left"), app("right")
    before = [[], [a, b, corner_left, corner_right]]
    new = app("new")
    after, moves, lost = plan(before, [[], [a, b, corner_left, corner_right, new]],
                              {1: {"a": 0, "b": 1, "left": 20, "right": 23}})
    assert after[1] == [a, b, new, corner_left, corner_right]
    assert moves == [(1, "right", 4, 23), (1, "left", 3, 20)]
    assert lost == []


def test_an_icon_whose_cell_is_now_taken_is_reported():
    before = [[], [app("a"), app("x")]]
    after = [[], [app("a"), app("b"), app("c"), app("x")]]
    assert plan(before, after, {1: {"a": 0, "x": 2}})[1:] == ([], ["x"])
