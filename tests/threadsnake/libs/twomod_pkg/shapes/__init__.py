"""Shapes, registered by name as their classes are made."""
registry = {}

def register(cls):
    registry[cls.__name__.lower()] = cls
    return cls

def make(name, *args):
    return registry[name](*args)

from shapes.flat import *
from shapes.solid import Cube
